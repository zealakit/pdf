import {
  DEFAULT_MAX_FETCH_BYTES,
  fetchSafeBytes,
  isBlockedPrivateHost,
} from "../net-safety.js";
import { PdfError } from "../types.js";

export type PdfElementLike = {
  readonly nodeType: 1;
  readonly tagName: string;
  readonly ownerDocument?:
    | {
        readonly defaultView?: unknown;
        readonly fonts?: { readonly ready?: Promise<unknown> } | undefined;
      }
    | null
    | undefined;
};

export type PdfStyledNode = {
  readonly tagName: string;
  readonly textContent?: string | undefined;
  readonly attrs?: Readonly<Record<string, string>> | undefined;
  readonly styles?: Readonly<Record<string, string>> | undefined;
  readonly children?: readonly PdfStyledNode[] | undefined;
};

export type PdfDomSnapshot = {
  readonly kind: "dom-snapshot";
  readonly root: PdfStyledNode;
  readonly baseUrl?: string | undefined;
};

export type HtmlAssetWarning = {
  readonly code: "asset-failed";
  readonly message: string;
  readonly target: string;
};

const CAPTURED_STYLE_PROPS = [
  "display",
  "flex-direction",
  "gap",
  "width",
  "max-width",
  "min-height",
  "margin",
  "padding",
  "border",
  "border-width",
  "border-color",
  "border-radius",
  "background-color",
  "color",
  "font-family",
  "font-size",
  "font-weight",
  "font-style",
  "line-height",
  "text-align",
  "text-decoration",
  "white-space",
  "break-inside",
  "page-break-inside",
  "break-before",
  "page-break-before",
  "break-after",
  "page-break-after",
  "orphans",
  "widows",
  "position",
  "transform",
  "animation",
] as const;

type DomNodeReflect = {
  readonly nodeType: number;
  readonly nodeValue?: string | null | undefined;
  readonly tagName?: string | undefined;
  readonly childNodes?: ArrayLike<DomNodeReflect> | undefined;
  readonly attributes?:
    | ArrayLike<{ readonly name: string; readonly value: string }>
    | undefined;
};

type ViewReflect = {
  readonly getComputedStyle?: (el: unknown) => {
    readonly getPropertyValue: (prop: string) => string;
  };
};

export function isPdfElementLike(input: unknown): input is PdfElementLike {
  if (typeof input !== "object" || input === null) {
    return false;
  }
  const rec = input as {
    readonly nodeType?: unknown;
    readonly tagName?: unknown;
    readonly kind?: unknown;
  };
  return (
    rec.kind !== "dom-snapshot" &&
    rec.nodeType === 1 &&
    typeof rec.tagName === "string"
  );
}

function isSafeAssetUrl(raw: string, baseUrl?: string): string | null {
  try {
    const resolved = baseUrl ? new URL(raw, baseUrl) : new URL(raw);
    if (resolved.protocol === "data:") {
      return resolved.href;
    }
    if (
      (resolved.protocol === "https:" || resolved.protocol === "http:") &&
      !isBlockedPrivateHost(resolved.hostname)
    ) {
      return resolved.href;
    }
    return null;
  } catch {
    return null;
  }
}

const DEFAULT_MAX_EXTERNAL_ASSETS = 32;
const DEFAULT_MAX_TOTAL_ASSET_BYTES = 16_777_216;
const DEFAULT_MAX_DOM_DEPTH = 64;
const DEFAULT_MAX_DOM_NODES = 50_000;

async function resolveImageUrl(
  rawSrc: string,
  baseUrl: string | undefined,
  assetFetcher:
    | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
    | undefined,
  onAssetError: "placeholder" | "omit" | "throw",
  signal: AbortSignal | undefined,
  warnings: HtmlAssetWarning[],
  resolvedImages: Record<string, Uint8Array>,
  budget?: { assets: number; totalBytes: number },
): Promise<boolean> {
  if (Object.hasOwn(resolvedImages, rawSrc)) {
    return true;
  }
  const safeUrl = isSafeAssetUrl(rawSrc, baseUrl);
  if (safeUrl === null) {
    if (onAssetError === "throw") {
      throw new PdfError(
        "PDF4008_ASSET_LOAD_FAILED",
        "manipulate",
        `Unsafe or invalid image URL: ${rawSrc}`,
        true,
        { url: rawSrc, reason: "unsafe_url" },
      );
    }
    if (onAssetError === "placeholder") {
      warnings.push({
        code: "asset-failed",
        message: `Blocked or invalid asset URL "${rawSrc}".`,
        target: rawSrc,
      });
    }
    return onAssetError === "placeholder";
  }

  try {
    if (budget !== undefined && budget.assets >= DEFAULT_MAX_EXTERNAL_ASSETS) {
      throw new Error("asset_count_limit_exceeded");
    }
    let bytes: Uint8Array;
    if (assetFetcher !== undefined) {
      bytes = await assetFetcher(safeUrl, signal);
    } else if (safeUrl.startsWith("data:")) {
      const comma = safeUrl.indexOf(",");
      if (comma !== -1 && safeUrl.slice(0, comma).includes(";base64")) {
        const b64 = safeUrl.slice(comma + 1);
        if (Math.floor((b64.length * 3) / 4) > 4_194_304) {
          throw new Error("asset_too_large");
        }
        const bin = atob(b64);
        bytes = new Uint8Array(bin.length);
        for (let i = 0; i < bin.length; i++) {
          bytes[i] = bin.charCodeAt(i);
        }
      } else {
        bytes = new Uint8Array(0);
      }
    } else {
      bytes = await fetchSafeBytes(safeUrl, {
        signal,
        maxBytes: DEFAULT_MAX_FETCH_BYTES,
      });
    }
    if (bytes.byteLength > 4_194_304) {
      throw new Error("asset_too_large");
    }
    if (budget !== undefined) {
      if (
        budget.totalBytes + bytes.byteLength >
        DEFAULT_MAX_TOTAL_ASSET_BYTES
      ) {
        throw new Error("total_asset_bytes_exceeded");
      }
      budget.assets += 1;
      budget.totalBytes += bytes.byteLength;
    }
    if (bytes.byteLength > 0) {
      resolvedImages[rawSrc] = bytes;
    }
    return true;
  } catch (err) {
    const reason = err instanceof Error ? err.message : String(err);
    if (onAssetError === "throw") {
      throw new PdfError(
        "PDF4008_ASSET_LOAD_FAILED",
        "manipulate",
        `Failed to load HTML asset "${safeUrl}": ${reason}`,
        true,
        { url: safeUrl, reason },
      );
    }
    if (onAssetError === "placeholder") {
      warnings.push({
        code: "asset-failed",
        message: `Failed to load asset "${safeUrl}": ${reason}`,
        target: safeUrl,
      });
    }
    return onAssetError === "placeholder";
  }
}

async function walkNode(
  node: DomNodeReflect,
  view: ViewReflect,
  opts: {
    readonly baseUrl?: string | undefined;
    readonly assetFetcher?:
      | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
      | undefined;
    readonly onAssetError: "placeholder" | "omit" | "throw";
    readonly signal?: AbortSignal | undefined;
    readonly warnings: HtmlAssetWarning[];
    readonly resolvedImages: Record<string, Uint8Array>;
    readonly budget: { assets: number; totalBytes: number };
  },
  depth = 0,
  counter: { nodes: number } = { nodes: 0 },
): Promise<PdfStyledNode | null> {
  if (
    depth >= DEFAULT_MAX_DOM_DEPTH ||
    counter.nodes >= DEFAULT_MAX_DOM_NODES
  ) {
    return null;
  }
  counter.nodes += 1;
  if (node.nodeType === 3) {
    const txt = node.nodeValue ?? "";
    if (!txt) {
      return null;
    }
    return { tagName: "#text", textContent: txt };
  }
  if (node.nodeType !== 1 || !node.tagName) {
    return null;
  }

  const tagName = node.tagName.toLowerCase();
  const attrs: Record<string, string> = Object.create(null) as Record<
    string,
    string
  >;
  if (node.attributes) {
    for (let i = 0; i < node.attributes.length; i++) {
      const attr = node.attributes[i];
      if (attr) {
        attrs[attr.name.toLowerCase()] = attr.value;
      }
    }
  }

  if (tagName === "img" && attrs["src"] !== undefined) {
    const keep = await resolveImageUrl(
      attrs["src"],
      opts.baseUrl,
      opts.assetFetcher,
      opts.onAssetError,
      opts.signal,
      opts.warnings,
      opts.resolvedImages,
      opts.budget,
    );
    if (!keep) {
      return null;
    }
  }

  const styles: Record<string, string> = {};
  const computed = view.getComputedStyle?.(node);
  if (computed) {
    for (const prop of CAPTURED_STYLE_PROPS) {
      const val = computed.getPropertyValue(prop);
      if (val) {
        styles[prop] = val;
      }
    }
  }

  const children: PdfStyledNode[] = [];
  if (node.childNodes) {
    for (let i = 0; i < node.childNodes.length; i++) {
      const ch = node.childNodes[i];
      if (ch) {
        const mapped = await walkNode(ch, view, opts, depth + 1, counter);
        if (mapped !== null) {
          children.push(mapped);
        }
      }
    }
  }

  return {
    tagName,
    attrs,
    styles,
    children,
  };
}

export async function captureElementSnapshot(
  element: PdfElementLike,
  options: {
    readonly waitForFonts?: boolean | undefined;
    readonly baseUrl?: string | undefined;
    readonly assetFetcher?:
      | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
      | undefined;
    readonly onAssetError?: "placeholder" | "omit" | "throw" | undefined;
    readonly signal?: AbortSignal | undefined;
  },
): Promise<{
  readonly snapshot: PdfDomSnapshot;
  readonly assetWarnings: readonly HtmlAssetWarning[];
  readonly resolvedImages: Readonly<Record<string, Uint8Array>>;
}> {
  const doc = element.ownerDocument;
  const view = doc?.defaultView as ViewReflect | undefined;
  if (!view || typeof view.getComputedStyle !== "function") {
    throw new PdfError(
      "PDF4007_DOM_UNAVAILABLE",
      "manipulate",
      "DOM element input requires a browser DOM environment with getComputedStyle.",
      true,
      { runtime: typeof process !== "undefined" ? "node" : "non-dom" },
    );
  }

  if (options.waitForFonts !== false && doc?.fonts?.ready !== undefined) {
    await doc.fonts.ready;
  }

  const assetWarnings: HtmlAssetWarning[] = [];
  const resolvedImages: Record<string, Uint8Array> = {};
  const budget = { assets: 0, totalBytes: 0 };
  const root = await walkNode(element as unknown as DomNodeReflect, view, {
    baseUrl: options.baseUrl,
    assetFetcher: options.assetFetcher,
    onAssetError: options.onAssetError ?? "placeholder",
    signal: options.signal,
    warnings: assetWarnings,
    resolvedImages,
    budget,
  });

  if (root === null) {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "manipulate",
      "Unable to capture DOM element snapshot.",
      true,
      { field: "input" },
    );
  }

  return {
    snapshot: {
      kind: "dom-snapshot",
      root,
      baseUrl: options.baseUrl,
    },
    assetWarnings,
    resolvedImages,
  };
}

export async function checkHtmlStringAssets(
  html: string,
  options: {
    readonly baseUrl?: string | undefined;
    readonly assetFetcher?:
      | ((url: string, signal?: AbortSignal | undefined) => Promise<Uint8Array>)
      | undefined;
    readonly onAssetError?: "placeholder" | "omit" | "throw" | undefined;
    readonly preloadedAssets?: Readonly<Record<string, Uint8Array>> | undefined;
    readonly signal?: AbortSignal | undefined;
  },
): Promise<{
  readonly warnings: readonly HtmlAssetWarning[];
  readonly resolvedImages: Readonly<Record<string, Uint8Array>>;
}> {
  const warnings: HtmlAssetWarning[] = [];
  const resolvedImages: Record<string, Uint8Array> = Object.create(
    null,
  ) as Record<string, Uint8Array>;
  if (options.preloadedAssets !== undefined) {
    let preloadedBytes = 0;
    for (const [key, bytes] of Object.entries(options.preloadedAssets)) {
      if (key === "__proto__" || key === "constructor" || key === "prototype") {
        continue;
      }
      if (
        bytes.byteLength > 0 &&
        bytes.byteLength <= 4_194_304 &&
        preloadedBytes + bytes.byteLength <= DEFAULT_MAX_TOTAL_ASSET_BYTES
      ) {
        preloadedBytes += bytes.byteLength;
        resolvedImages[key] = bytes;
      }
    }
  }
  const policy = options.onAssetError ?? "placeholder";
  const budget = { assets: 0, totalBytes: 0 };
  const imgSrcRe =
    /<img\b[^>]*\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/gi;
  for (const match of html.matchAll(imgSrcRe)) {
    const src = match[1] ?? match[2] ?? match[3] ?? "";
    if (src) {
      await resolveImageUrl(
        src,
        options.baseUrl,
        options.assetFetcher,
        policy,
        options.signal,
        warnings,
        resolvedImages,
        budget,
      );
    }
  }
  return { warnings, resolvedImages };
}
