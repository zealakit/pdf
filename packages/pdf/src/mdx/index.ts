import { generatePdfWithMeta } from "../api.js";
import {
  convertPdfToMarkdown,
  parseMarkdownToBlocks,
} from "../markdown/index.js";
import {
  PdfError,
  type PdfBlockSpec,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfInput,
  type PdfMetadata,
  type PdfSafetyLimits,
} from "../types.js";
import { extractMdxFrontmatter, type MdxFrontmatter } from "./frontmatter.js";
import {
  parseMdxAst,
  type MdxAstNode,
  type MdxComponentMapper,
  type MdxComponentNode,
  type MdxExpressionPolicy,
} from "./parser.js";

export type {
  MdxAstNode,
  MdxComponentMapper,
  MdxComponentNode,
  MdxExpressionPolicy,
  MdxFrontmatter,
};

export type MdxToPdfOptions = PdfCallOptions & {
  readonly components?:
    | Readonly<Record<string, MdxComponentMapper>>
    | undefined;
  readonly expressionPolicy?: MdxExpressionPolicy | undefined;
  readonly includeFrontmatterHeader?: boolean | undefined;
  readonly pageSize?: "A4" | "Letter" | "Legal" | "A3" | "A5" | undefined;
  readonly limits?: PdfSafetyLimits | undefined;
};

export type MdxToPdfReportResult = {
  readonly bytes: Uint8Array;
  readonly frontmatter: MdxFrontmatter;
  readonly warnings: readonly string[];
  readonly pageCount: number;
};

export type PdfToMdxOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly pages?: readonly number[] | undefined;
  readonly startPage?: number | undefined;
  readonly endPage?: number | undefined;
  readonly includeFrontmatter?: boolean | undefined;
};

export type PdfToMdxResult = {
  readonly mdx: string;
  readonly frontmatter: MdxFrontmatter;
  readonly warnings: readonly string[];
};

const DEFAULT_MAX_MDX_BYTES = 4 * 1024 * 1024;
const DEFAULT_MAX_MDX_DEPTH = 64;
const DEFAULT_MAX_MDX_BLOCKS = 10_000;

function mapBuiltinComponent(
  node: MdxComponentNode,
  childrenToBlocks: (nodes: readonly MdxAstNode[]) => readonly PdfBlockSpec[],
): readonly PdfBlockSpec[] {
  switch (node.name) {
    case "PageBreak":
      return [{ kind: "pageBreak" }];
    case "Divider":
    case "Hr":
      return [{ kind: "horizontalRule" }];
    case "Spacer": {
      const size =
        typeof node.props["size"] === "number" ? node.props["size"] : 12;
      return [
        {
          kind: "box",
          paddingPt: Math.max(1, Math.min(120, size / 2)),
          children: [],
        },
      ];
    }
    case "Callout": {
      const kind = String(node.props["type"] ?? "info");
      const bg =
        kind === "warn" || kind === "warning"
          ? "#fff7ed"
          : kind === "danger" || kind === "error"
            ? "#fef2f2"
            : "#eff6ff";
      const border =
        kind === "warn" || kind === "warning"
          ? "#f97316"
          : kind === "danger" || kind === "error"
            ? "#ef4444"
            : "#3b82f6";
      const inner = childrenToBlocks(node.children);
      return [
        {
          kind: "box",
          paddingPt: 10,
          borderWidthPt: 1,
          borderColor: border,
          backgroundColor: bg,
          children:
            inner.length > 0
              ? inner
              : [{ kind: "paragraph", text: node.rawText }],
        },
      ];
    }
    case "Badge": {
      const label =
        typeof node.props["label"] === "string"
          ? node.props["label"]
          : node.rawText;
      return [
        {
          kind: "paragraph",
          text: `[${label}]`,
          runs: [{ text: `[${label}]`, bold: true }],
        },
      ];
    }
    case "Columns":
    case "Column":
      return childrenToBlocks(node.children);
    default: {
      const inner = childrenToBlocks(node.children);
      return inner.length > 0
        ? inner
        : node.rawText.trim().length > 0
          ? [{ kind: "paragraph", text: node.rawText.trim() }]
          : [];
    }
  }
}

function astToBlocks(
  nodes: readonly MdxAstNode[],
  custom: Readonly<Record<string, MdxComponentMapper>> | undefined,
  depth: number,
  maxDepth: number,
): readonly PdfBlockSpec[] {
  if (depth > maxDepth) {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "parse",
      `MDX block conversion exceeded maxRecursionDepth (${maxDepth}).`,
      false,
    );
  }
  const out: PdfBlockSpec[] = [];
  const childrenToBlocks = (
    childNodes: readonly MdxAstNode[],
  ): readonly PdfBlockSpec[] =>
    astToBlocks(childNodes, custom, depth + 1, maxDepth);

  for (const item of nodes) {
    if (item.kind === "markdown") {
      if (item.content.trim().length > 0) {
        out.push(...parseMarkdownToBlocks(item.content));
      }
    } else if (item.kind === "expression") {
      out.push({
        kind: "paragraph",
        text: item.raw,
        runs: [{ text: item.raw, code: true }],
      });
    } else {
      const mapper = custom?.[item.node.name];
      if (mapper) {
        out.push(...mapper(item.node, { childrenToBlocks }));
      } else {
        out.push(...mapBuiltinComponent(item.node, childrenToBlocks));
      }
    }
  }
  return out;
}

function countBlocksRecursive(blocks: readonly PdfBlockSpec[]): number {
  let total = 0;
  for (const block of blocks) {
    total += 1;
    if ("children" in block && Array.isArray(block.children)) {
      total += countBlocksRecursive(block.children);
    }
  }
  return total;
}

export async function convertMdxToPdfWithReport(
  mdx: string,
  options: MdxToPdfOptions = {},
): Promise<MdxToPdfReportResult> {
  const maxBytes = options.limits?.maxMarkupBytes ?? DEFAULT_MAX_MDX_BYTES;
  const maxDepth = options.limits?.maxRecursionDepth ?? DEFAULT_MAX_MDX_DEPTH;
  const maxBlocks = options.limits?.maxBlocks ?? DEFAULT_MAX_MDX_BLOCKS;

  if (mdx.length > maxBytes) {
    throw new PdfError(
      "PDF1002_INPUT_TOO_LARGE",
      "parse",
      `MDX input length ${mdx.length} exceeds maxMarkupBytes (${maxBytes}).`,
      false,
    );
  }

  const warnings: string[] = [];
  const { frontmatter, body } = extractMdxFrontmatter(mdx);
  const ast = parseMdxAst(body, {
    maxRecursionDepth: maxDepth,
    expressionPolicy: options.expressionPolicy ?? "inert-text",
    warnings,
  });

  const blocks: PdfBlockSpec[] = [];
  if (
    options.includeFrontmatterHeader &&
    typeof frontmatter["title"] === "string"
  ) {
    blocks.push({ kind: "heading", level: 1, text: frontmatter["title"] });
  }
  blocks.push(...astToBlocks(ast, options.components, 0, maxDepth));

  const totalBlockCount = countBlocksRecursive(blocks);
  if (totalBlockCount > maxBlocks) {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "manipulate",
      `MDX generated ${totalBlockCount} blocks, exceeding maxBlocks (${maxBlocks}).`,
      false,
    );
  }

  const metadata: Partial<PdfMetadata> = {
    ...(typeof frontmatter["title"] === "string"
      ? { title: frontmatter["title"] }
      : {}),
    ...(typeof frontmatter["author"] === "string"
      ? { author: frontmatter["author"] }
      : {}),
    ...(typeof frontmatter["subject"] === "string"
      ? { subject: frontmatter["subject"] }
      : {}),
    ...(Array.isArray(frontmatter["keywords"])
      ? { keywords: frontmatter["keywords"].join(", ") }
      : typeof frontmatter["keywords"] === "string"
        ? { keywords: frontmatter["keywords"] }
        : {}),
  };

  const resolvedPageSize =
    options.pageSize === "Legal"
      ? { widthPt: 612, heightPt: 1008 }
      : options.pageSize === "A3"
        ? { widthPt: 841.89, heightPt: 1190.55 }
        : options.pageSize === "A5"
          ? { widthPt: 419.53, heightPt: 595.28 }
          : (options.pageSize ?? "A4");

  const generated = await generatePdfWithMeta(
    {
      pageSize: resolvedPageSize,
      metadata,
      blocks: blocks.length > 0 ? blocks : [{ kind: "paragraph", text: "" }],
    },
    options,
  );

  return {
    bytes: generated.pdfBytes,
    frontmatter,
    warnings,
    pageCount: generated.pageCount,
  };
}

export async function convertMdxToPdf(
  mdx: string,
  options: MdxToPdfOptions = {},
): Promise<Uint8Array> {
  const report = await convertMdxToPdfWithReport(mdx, options);
  return report.bytes;
}

export const mdxToPdf = convertMdxToPdf;

function findClosingBackticks(
  line: string,
  from: number,
  tickCount: number,
): number {
  let idx = from;
  while (idx < line.length) {
    if (line[idx] === "`") {
      let run = 0;
      while (idx + run < line.length && line[idx + run] === "`") {
        run++;
      }
      if (run === tickCount) {
        return idx;
      }
      idx += run;
      continue;
    }
    idx++;
  }
  return -1;
}

function escapeInlineMdxLine(line: string): string {
  let out = "";
  let i = 0;
  while (i < line.length) {
    if (line[i] === "`") {
      let tickCount = 0;
      while (i + tickCount < line.length && line[i + tickCount] === "`") {
        tickCount++;
      }
      const ticks = "`".repeat(tickCount);
      const closeIdx = findClosingBackticks(line, i + tickCount, tickCount);
      if (closeIdx !== -1) {
        out += line.slice(i, closeIdx + tickCount);
        i = closeIdx + tickCount;
        continue;
      }
      out += ticks;
      i += tickCount;
      continue;
    }
    const nextTick = line.indexOf("`", i);
    const seg = nextTick === -1 ? line.slice(i) : line.slice(i, nextTick);
    out += seg
      .replace(/\{/g, "\\{")
      .replace(/\}/g, "\\}")
      .replace(/<(?=[A-Za-z_$/!>])/g, "\\<");
    if (nextTick === -1) {
      break;
    }
    i = nextTick;
  }
  return out;
}

export function escapeMdxText(
  markdown: string,
  options?: { readonly includeFrontmatter?: boolean | undefined },
): string {
  // Escape bare JSX/expression delimiters outside YAML frontmatter, fenced code blocks, and inline code spans so output is valid MDX.
  const lines = markdown.split("\n");
  let startIdx = 0;
  if (
    (options?.includeFrontmatter ?? true) &&
    (lines[0] ?? "").trim() === "---"
  ) {
    for (let j = 1; j < lines.length; j++) {
      if ((lines[j] ?? "").trim() === "---") {
        startIdx = j + 1;
        break;
      }
    }
  }
  const fenceRe = /^ {0,3}(`{3,}|~{3,})/;
  let fenceMarker: string | null = null;
  return lines
    .map((line, idx) => {
      if (idx < startIdx) return line;
      const fenceMatch = fenceRe.exec(line);
      if (fenceMarker !== null) {
        if (
          fenceMatch !== null &&
          fenceMatch[1] !== undefined &&
          fenceMatch[1][0] === fenceMarker[0] &&
          fenceMatch[1].length >= fenceMarker.length &&
          line.slice(fenceMatch[0].length).trim().length === 0
        ) {
          fenceMarker = null;
        }
        return line;
      }
      if (fenceMatch !== null && fenceMatch[1] !== undefined) {
        fenceMarker = fenceMatch[1];
        return line;
      }
      const isImportExport = /^\s*(?:import|export)(?:[\s"'`*{/(\\]|$)/.test(
        line,
      );
      const escaped = escapeInlineMdxLine(line);
      return isImportExport
        ? escaped.replace(/^(\s*)(import|export)/, "$1\\$2")
        : escaped;
    })
    .join("\n");
}

export async function convertPdfToMdx(
  input: PdfInput | PdfDocumentHandle,
  options: PdfToMdxOptions = {},
): Promise<PdfToMdxResult> {
  const md = await convertPdfToMarkdown(input, {
    ...options,
    includeFrontmatter: options.includeFrontmatter ?? true,
  });

  const fm: Record<string, string> = Object.create(null) as Record<
    string,
    string
  >;
  if (md.frontmatter) {
    for (const [k, v] of Object.entries(md.frontmatter)) {
      fm[k] = String(v);
    }
  }

  return {
    mdx: escapeMdxText(md.markdown, {
      includeFrontmatter: options.includeFrontmatter ?? true,
    }),
    frontmatter: fm,
    warnings: md.warnings.map((w) => w.message),
  };
}

export const pdfToMdx = convertPdfToMdx;
