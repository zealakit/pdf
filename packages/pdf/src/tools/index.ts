import {
  convertToPdfA,
  embedOcrTextLayer,
  extractOutline,
  extractTables,
  extractText,
  fillForm,
  generatePdf,
  getFormFields,
  inspectPdf,
  mergePdfs,
  openPdf,
  optimizePdf,
  searchText,
  splitPdf,
  validatePdfArchival,
} from "../api.js";
import {
  PdfError,
  type ApplyEditsOptions,
  type FormFieldValues,
  type GeneratePdfSpec,
  type PageRangeSpec,
  type PdfArchivalProfile,
  type PdfDomain,
  type PdfErrorCode,
  type PdfImageReplacement,
  type PdfSafetyLimits,
  type PdfSaveMode,
} from "../types.js";
import {
  PDF_TOOL_DEFINITIONS,
  type JsonSchema,
  type PdfToolDefinition,
} from "./schemas.js";

export { PDF_TOOL_DEFINITIONS, type JsonSchema, type PdfToolDefinition };

export type PdfToolHost = {
  readonly getBytes: (ref: string) => Promise<Uint8Array>;
  readonly putBytes: (bytes: Uint8Array, mimeType: string) => Promise<string>;
};

export type PdfToolPolicy = {
  readonly maxPagesPerExtract?: number | undefined;
  readonly maxPagesPerRender?: number | undefined;
  readonly maxTextChars?: number | undefined;
  readonly maxInlineBase64Bytes?: number | undefined;
  readonly maxInputBytes?: number | undefined;
  readonly limits?: PdfSafetyLimits | undefined;
};

export type PdfToolResult =
  | { readonly ok: true; readonly data: unknown }
  | {
      readonly ok: false;
      readonly error: {
        readonly code: PdfErrorCode;
        readonly domain: PdfDomain;
        readonly recoverable: boolean;
        readonly message: string;
        readonly details?: Readonly<Record<string, unknown>> | undefined;
      };
    };

const FORBIDDEN_KEYS = new Set(["__proto__", "constructor", "prototype"]);

function sanitizeNullProto(val: unknown, depth = 0): unknown {
  if (depth > 16) {
    throw new PdfError(
      "PDF1006_INVALID_TOOL_ARGS",
      "runtime",
      "Tool argument nesting exceeds max depth (16).",
      true,
    );
  }
  if (val === null || typeof val !== "object") {
    return val;
  }
  if (Array.isArray(val)) {
    return val.map((item) => sanitizeNullProto(item, depth + 1));
  }
  const clean = Object.create(null) as Record<string, unknown>;
  for (const key of Object.keys(val)) {
    if (FORBIDDEN_KEYS.has(key)) {
      throw new PdfError(
        "PDF1006_INVALID_TOOL_ARGS",
        "runtime",
        `Forbidden property key "${key}" in tool arguments.`,
        true,
        { key },
      );
    }
    clean[key] = sanitizeNullProto(
      (val as Record<string, unknown>)[key],
      depth + 1,
    );
  }
  return clean;
}

function isSafeHttpUrl(raw: string): boolean {
  try {
    const parsed = new URL(raw);
    return parsed.protocol === "http:" || parsed.protocol === "https:";
  } catch {
    return false;
  }
}

function validateSpecUrls(val: unknown): void {
  if (val === null || typeof val !== "object") {
    return;
  }
  if (Array.isArray(val)) {
    for (const item of val) {
      validateSpecUrls(item);
    }
    return;
  }
  const rec = val as Record<string, unknown>;
  for (const [k, v] of Object.entries(rec)) {
    if (
      (k === "href" || k === "url" || k === "linkUrl") &&
      typeof v === "string" &&
      !isSafeHttpUrl(v)
    ) {
      throw new PdfError(
        "PDF4004_GENERATE_SPEC_INVALID",
        "manipulate",
        `Unsafe or invalid URL in generatePdf spec: ${k}`,
        true,
        { field: k },
      );
    }
    validateSpecUrls(v);
  }
}

const TOOL_SCHEMA_MAP = new Map<string, PdfToolDefinition>(
  PDF_TOOL_DEFINITIONS.map((d) => [d.name, d]),
);

function validateToolArgsAgainstSchema(
  toolName: string,
  args: Record<string, unknown>,
): void {
  const def = TOOL_SCHEMA_MAP.get(toolName);
  if (def === undefined) {
    return;
  }
  const schema = def.inputSchema as {
    readonly required?: readonly string[] | undefined;
    readonly properties?: Readonly<Record<string, unknown>> | undefined;
    readonly additionalProperties?: boolean | undefined;
  };
  if (Array.isArray(schema.required)) {
    for (const reqKey of schema.required) {
      if (args[reqKey] === undefined) {
        throw new PdfError(
          "PDF1006_INVALID_TOOL_ARGS",
          "runtime",
          `${toolName} missing required argument "${reqKey}".`,
          true,
          { toolName, field: reqKey },
        );
      }
    }
  }
  if (
    schema.additionalProperties === false &&
    schema.properties !== undefined
  ) {
    const allowed = new Set(Object.keys(schema.properties));
    for (const key of Object.keys(args)) {
      if (!allowed.has(key)) {
        throw new PdfError(
          "PDF1006_INVALID_TOOL_ARGS",
          "runtime",
          `${toolName} received unknown argument "${key}".`,
          true,
          { toolName, field: key },
        );
      }
    }
  }
}

async function resolveImageRefBytes(
  host: PdfToolHost,
  ref: unknown,
  maxInputBytes: number,
  contextLabel: string,
): Promise<Uint8Array> {
  if (typeof ref !== "string" || ref.length === 0) {
    throw new PdfError(
      "PDF1006_INVALID_TOOL_ARGS",
      "runtime",
      `Invalid imageRef for ${contextLabel}.`,
      true,
      { field: contextLabel },
    );
  }
  const imgBytes = await host.getBytes(ref);
  if (
    imgBytes.byteLength === 0 ||
    imgBytes.byteLength > maxInputBytes ||
    !isValidImageMagic(imgBytes)
  ) {
    throw new PdfError(
      "PDF1006_INVALID_TOOL_ARGS",
      "runtime",
      `Invalid or oversized image asset referenced by ${contextLabel}.`,
      true,
      { field: contextLabel },
    );
  }
  return imgBytes;
}

async function resolveImageRefsRecord(
  host: PdfToolHost,
  rawImageRefs: unknown,
  maxInputBytes: number,
): Promise<Record<string, Uint8Array> | undefined> {
  if (
    typeof rawImageRefs !== "object" ||
    rawImageRefs === null ||
    Array.isArray(rawImageRefs)
  ) {
    return undefined;
  }
  const resolved = Object.create(null) as Record<string, Uint8Array>;
  for (const [assetKey, refVal] of Object.entries(rawImageRefs)) {
    resolved[assetKey] = await resolveImageRefBytes(
      host,
      refVal,
      maxInputBytes,
      `imageRefs.${assetKey}`,
    );
  }
  return resolved;
}

function toBase64(bytes: Uint8Array): string {
  if (typeof Buffer !== "undefined") {
    return Buffer.from(
      bytes.buffer,
      bytes.byteOffset,
      bytes.byteLength,
    ).toString("base64");
  }
  let bin = "";
  for (const b of bytes) {
    bin += String.fromCharCode(b);
  }
  return btoa(bin);
}

function isValidImageMagic(bytes: Uint8Array): boolean {
  if (
    bytes.byteLength >= 8 &&
    bytes[0] === 0x89 &&
    bytes[1] === 0x50 &&
    bytes[2] === 0x4e &&
    bytes[3] === 0x47
  ) {
    return true;
  }
  if (
    bytes.byteLength >= 3 &&
    bytes[0] === 0xff &&
    bytes[1] === 0xd8 &&
    bytes[2] === 0xff
  ) {
    return true;
  }
  if (
    bytes.byteLength >= 12 &&
    bytes[0] === 0x52 &&
    bytes[1] === 0x49 &&
    bytes[2] === 0x46 &&
    bytes[3] === 0x46 &&
    bytes[8] === 0x57 &&
    bytes[9] === 0x45 &&
    bytes[10] === 0x42 &&
    bytes[11] === 0x50
  ) {
    return true;
  }
  return false;
}

export function createPdfToolExecutor(
  host: PdfToolHost,
  policy?: PdfToolPolicy,
) {
  const maxPagesPerExtract = policy?.maxPagesPerExtract ?? 10;
  const maxPagesPerRender = policy?.maxPagesPerRender ?? 5;
  const maxTextChars = policy?.maxTextChars ?? 100_000;
  const maxInlineBase64Bytes = policy?.maxInlineBase64Bytes ?? 262_144;
  const maxInputBytes =
    policy?.maxInputBytes ?? policy?.limits?.maxInputBytes ?? 52_428_800;
  const limits: PdfSafetyLimits | undefined =
    policy?.limits !== undefined
      ? policy.limits
      : policy?.maxInputBytes !== undefined
        ? { maxInputBytes: policy.maxInputBytes }
        : undefined;

  return async function executePdfTool(
    toolName: string,
    rawArgs: unknown,
    options?: { readonly signal?: AbortSignal | undefined },
  ): Promise<PdfToolResult> {
    try {
      if (options?.signal?.aborted) {
        throw new PdfError(
          "PDF1005_ABORTED",
          "runtime",
          `Tool "${toolName}" aborted.`,
          true,
          { toolName },
        );
      }
      const args = sanitizeNullProto(rawArgs) as Record<string, unknown>;
      if (args === null || typeof args !== "object" || Array.isArray(args)) {
        throw new PdfError(
          "PDF1006_INVALID_TOOL_ARGS",
          "runtime",
          "Tool arguments must be a JSON object.",
          true,
        );
      }
      validateToolArgsAgainstSchema(toolName, args);

      switch (toolName) {
        case "pdf_inspect": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const data = await inspectPdf(bytes, { password, limits });
          return { ok: true, data };
        }
        case "pdf_extract_outline": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const outline = await extractOutline(bytes, { password, limits });
          return { ok: true, data: { outline } };
        }
        case "pdf_extract_text": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const insp = await inspectPdf(bytes, { password, limits });
          const reqPages = Array.isArray(args["pages"])
            ? (args["pages"] as number[])
            : undefined;
          const startPage =
            typeof args["startPage"] === "number" ? args["startPage"] : 0;
          const endPage =
            typeof args["endPage"] === "number"
              ? args["endPage"]
              : Math.min(
                  insp.pageCount - 1,
                  startPage + maxPagesPerExtract - 1,
                );

          let boundedPages: number[];
          let nextPageIndex: number | null = null;
          let truncated = false;

          if (reqPages !== undefined) {
            if (reqPages.length > maxPagesPerExtract) {
              boundedPages = reqPages.slice(0, maxPagesPerExtract);
              truncated = true;
              nextPageIndex = reqPages[maxPagesPerExtract] ?? null;
            } else {
              boundedPages = reqPages;
            }
          } else {
            const clampedEnd = Math.min(
              endPage,
              startPage + maxPagesPerExtract - 1,
              Math.max(0, insp.pageCount - 1),
            );
            boundedPages = [];
            for (let p = startPage; p <= clampedEnd; p++) {
              boundedPages.push(p);
            }
            if (clampedEnd + 1 < insp.pageCount) {
              truncated = true;
              nextPageIndex = clampedEnd + 1;
            }
          }

          const extracted = await extractText(bytes, {
            password,
            limits,
            pages: boundedPages,
          });

          let totalChars = 0;
          const outPages: {
            readonly pageIndex: number;
            readonly text: string;
          }[] = [];
          for (const p of extracted) {
            const remaining = maxTextChars - totalChars;
            if (remaining <= 0) {
              truncated = true;
              nextPageIndex = p.pageIndex;
              break;
            }
            if (p.text.length > remaining) {
              outPages.push({
                pageIndex: p.pageIndex,
                text: p.text.slice(0, remaining),
              });
              totalChars += remaining;
              truncated = true;
              nextPageIndex =
                p.pageIndex + 1 < insp.pageCount ? p.pageIndex + 1 : null;
              break;
            }
            outPages.push({ pageIndex: p.pageIndex, text: p.text });
            totalChars += p.text.length;
          }

          return {
            ok: true,
            data: { pages: outPages, truncated, nextPageIndex },
          };
        }
        case "pdf_extract_tables": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const reqPages = Array.isArray(args["pages"])
            ? (args["pages"] as number[])
            : undefined;
          const insp =
            reqPages === undefined
              ? await inspectPdf(bytes, { password, limits })
              : undefined;
          const boundedPages =
            reqPages !== undefined
              ? reqPages.slice(0, maxPagesPerExtract)
              : Array.from(
                  {
                    length: Math.min(maxPagesPerExtract, insp?.pageCount ?? 0),
                  },
                  (_, i) => i,
                );
          let truncated =
            (reqPages !== undefined && reqPages.length > maxPagesPerExtract) ||
            (insp !== undefined && insp.pageCount > maxPagesPerExtract);
          let nextPageIndex: number | null =
            reqPages !== undefined && reqPages.length > maxPagesPerExtract
              ? (reqPages[maxPagesPerExtract] ?? null)
              : insp !== undefined && insp.pageCount > maxPagesPerExtract
                ? maxPagesPerExtract
                : null;
          const fmt = args["format"] as "json" | "markdown" | "csv" | undefined;
          const tables = await extractTables(bytes, {
            password,
            limits,
            pages: boundedPages,
            includeMarkdown: fmt === undefined || fmt === "markdown",
            includeCsv: fmt === undefined || fmt === "csv",
          });
          let outTables = tables;
          if (JSON.stringify(tables).length > maxTextChars) {
            truncated = true;
            const kept = [];
            let charCount = 2;
            for (const t of tables) {
              const len = JSON.stringify(t).length + 1;
              if (kept.length > 0 && charCount + len > maxTextChars) {
                nextPageIndex = t.pageIndex;
                break;
              }
              kept.push(t);
              charCount += len;
            }
            outTables = kept;
          }
          return {
            ok: true,
            data: { tables: outTables, truncated, nextPageIndex },
          };
        }
        case "pdf_search": {
          const query = String(args["query"] ?? "");
          if (query.length === 0) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "pdf_search requires a non-empty query string.",
              true,
              { field: "query" },
            );
          }
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const maxMatches =
            typeof args["maxMatches"] === "number"
              ? Math.max(1, Math.min(200, Math.floor(args["maxMatches"])))
              : undefined;
          const matches = await searchText(bytes, {
            password,
            limits,
            query,
            pages: Array.isArray(args["pages"])
              ? (args["pages"] as number[])
              : undefined,
            caseSensitive:
              typeof args["caseSensitive"] === "boolean"
                ? args["caseSensitive"]
                : undefined,
            diacriticInsensitive:
              typeof args["diacriticInsensitive"] === "boolean"
                ? args["diacriticInsensitive"]
                : undefined,
            maxMatches,
          });
          return { ok: true, data: { matches } };
        }
        case "pdf_render_pages": {
          const pages = Array.isArray(args["pages"])
            ? (args["pages"] as number[])
            : [];
          if (pages.length < 1 || pages.length > maxPagesPerRender) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              `pdf_render_pages requires 1 to ${maxPagesPerRender} page indices.`,
              true,
            );
          }
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const format =
            (args["format"] as "webp" | "jpeg" | "png" | undefined) ?? "webp";
          const rawDim =
            typeof args["maxDimension"] === "number"
              ? args["maxDimension"]
              : 1024;
          const maxDimension = Math.max(
            256,
            Math.min(2048, Math.floor(rawDim)),
          );
          const includeBase64 = args["includeBase64"] === true;

          const hiddenLayerIds = Array.isArray(args["hiddenLayerIds"])
            ? (args["hiddenLayerIds"] as readonly string[])
            : undefined;
          const visibleLayerIds = Array.isArray(args["visibleLayerIds"])
            ? (args["visibleLayerIds"] as readonly string[])
            : undefined;

          const { renderPage } = await import("../render/index.js");
          const rendered: unknown[] = [];
          for (const pageIndex of pages) {
            const res = await renderPage(bytes, pageIndex, {
              password,
              limits,
              format,
              maxDimension,
              hiddenLayerIds,
              visibleLayerIds,
            });
            if (res.format === "raw-rgba") {
              continue;
            }
            const outputRef = await host.putBytes(res.data, res.mimeType);
            const includeInline =
              includeBase64 && res.data.byteLength <= maxInlineBase64Bytes;
            rendered.push({
              pageIndex: res.pageIndex,
              widthPx: res.widthPx,
              heightPx: res.heightPx,
              mimeType: res.mimeType,
              byteLength: res.data.byteLength,
              outputRef,
              imageRef: outputRef,
              ...(includeInline ? { base64: toBase64(res.data) } : {}),
            });
          }
          return { ok: true, data: { pages: rendered } };
        }
        case "pdf_split": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const ranges = args["ranges"] as readonly PageRangeSpec[];
          const outBytes = await splitPdf(bytes, ranges, {
            password,
            limits,
            preserveOutline:
              typeof args["preserveOutline"] === "boolean"
                ? args["preserveOutline"]
                : undefined,
          });
          const insp = await inspectPdf(outBytes);
          const outputRef = await host.putBytes(outBytes, "application/pdf");
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: insp.pageCount,
              byteLength: outBytes.byteLength,
            },
          };
        }
        case "pdf_merge": {
          const refs = Array.isArray(args["fileRefs"])
            ? (args["fileRefs"] as string[])
            : [];
          if (refs.length < 2 || refs.length > 32) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "pdf_merge requires 2 to 32 fileRefs.",
              true,
            );
          }
          const inputs = await Promise.all(refs.map((r) => host.getBytes(r)));
          const outBytes = await mergePdfs(inputs, {
            limits,
            formConflictPolicy: args["formConflictPolicy"] as
              | "rename"
              | "preserve"
              | "flatten"
              | undefined,
          });
          const insp = await inspectPdf(outBytes);
          const outputRef = await host.putBytes(outBytes, "application/pdf");
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: insp.pageCount,
              byteLength: outBytes.byteLength,
            },
          };
        }
        case "pdf_get_form_fields": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const fields = await getFormFields(bytes, { password, limits });
          return { ok: true, data: { fields } };
        }
        case "pdf_fill_form": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const outBytes = await fillForm(bytes, {
            password,
            limits,
            values: args["values"] as FormFieldValues,
            flatten:
              typeof args["flatten"] === "boolean"
                ? args["flatten"]
                : undefined,
          });
          const outputRef = await host.putBytes(outBytes, "application/pdf");
          return {
            ok: true,
            data: { outputRef, byteLength: outBytes.byteLength },
          };
        }
        case "pdf_apply_edits": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const doc = await openPdf(bytes, { password, limits });
          try {
            const insp = await doc.inspect();
            const saveMode = args["saveMode"] as PdfSaveMode | undefined;
            const rawImgRepl = Array.isArray(args["imageReplacements"])
              ? (args["imageReplacements"] as readonly Record<
                  string,
                  unknown
                >[])
              : undefined;
            let imageReplacements: PdfImageReplacement[] | undefined;
            if (rawImgRepl !== undefined) {
              imageReplacements = [];
              for (const item of rawImgRepl) {
                if (
                  item["imageBytes"] === undefined &&
                  typeof item["imageRef"] === "string"
                ) {
                  const imgBytes = await resolveImageRefBytes(
                    host,
                    item["imageRef"],
                    maxInputBytes,
                    "imageReplacements",
                  );
                  imageReplacements.push({
                    ...(item as Omit<PdfImageReplacement, "imageBytes">),
                    imageBytes: imgBytes,
                  });
                } else {
                  imageReplacements.push(
                    item as unknown as PdfImageReplacement,
                  );
                }
              }
            }
            const outBytes = await doc.applyEditsAndExport({
              annotations: args[
                "annotations"
              ] as ApplyEditsOptions["annotations"],
              deleteAnnotationIds: args[
                "deleteAnnotationIds"
              ] as ApplyEditsOptions["deleteAnnotationIds"],
              imageReplacements,
              formValues: args["formValues"] as FormFieldValues | undefined,
              metadata: args["metadata"] as ApplyEditsOptions["metadata"],
              redactions: args["redactions"] as ApplyEditsOptions["redactions"],
              contentPatches: args[
                "contentPatches"
              ] as ApplyEditsOptions["contentPatches"],
              saveMode,
              flatten:
                typeof args["flatten"] === "boolean"
                  ? args["flatten"]
                  : undefined,
            });
            const outInsp = await inspectPdf(outBytes);
            const outputRef = await host.putBytes(outBytes, "application/pdf");
            const saveModeUsed: "rewrite" | "incremental" =
              saveMode === "incremental" ||
              (saveMode !== "rewrite" &&
                insp.hasDigitalSignatures &&
                !args["redactions"] &&
                !args["contentPatches"] &&
                args["flatten"] !== true)
                ? "incremental"
                : "rewrite";
            return {
              ok: true,
              data: {
                outputRef,
                pageCount: outInsp.pageCount,
                byteLength: outBytes.byteLength,
                saveModeUsed,
              },
            };
          } finally {
            await doc.dispose();
          }
        }
        case "pdf_convert_html": {
          const html = String(args["html"] ?? "");
          if (html.length === 0 || html.length > 2_097_152) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "pdf_convert_html requires html between 1 and 2,097,152 chars.",
              true,
            );
          }
          const resolvedAssets = await resolveImageRefsRecord(
            host,
            args["imageRefs"],
            maxInputBytes,
          );
          const { convertHtmlToPdfWithReport } =
            await import("../html/index.js");
          const result = await convertHtmlToPdfWithReport(html, {
            pageSize: args["pageSize"] as GeneratePdfSpec["pageSize"],
            orientation: args["orientation"] as GeneratePdfSpec["orientation"],
            marginsPt: args["marginsPt"] as GeneratePdfSpec["marginsPt"],
            headerText:
              typeof args["headerText"] === "string"
                ? args["headerText"]
                : undefined,
            footerText:
              typeof args["footerText"] === "string"
                ? args["footerText"]
                : undefined,
            baseCss:
              typeof args["baseCss"] === "string" ? args["baseCss"] : undefined,
            assets: resolvedAssets,
            archivalProfile:
              args["archivalProfile"] === "PDF/A-2b" ? "PDF/A-2b" : undefined,
            limits,
          });
          const outputRef = await host.putBytes(
            result.pdfBytes,
            "application/pdf",
          );
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: result.pageCount,
              byteLength: result.pdfBytes.byteLength,
              warnings: result.warnings,
            },
          };
        }
        case "pdf_generate": {
          const spec = args["spec"] as GeneratePdfSpec | undefined;
          if (
            spec === undefined ||
            !Array.isArray(spec.blocks) ||
            spec.blocks.length > 5000
          ) {
            throw new PdfError(
              "PDF4004_GENERATE_SPEC_INVALID",
              "manipulate",
              "Invalid generatePdf spec.",
              true,
            );
          }
          validateSpecUrls(spec);
          const resolvedBlocks = [];
          for (const block of spec.blocks) {
            const b = block as Record<string, unknown>;
            if (
              b["kind"] === "image" &&
              b["bytes"] === undefined &&
              typeof b["imageRef"] === "string"
            ) {
              const imgBytes = await resolveImageRefBytes(
                host,
                b["imageRef"],
                maxInputBytes,
                "spec.blocks[].imageRef",
              );
              resolvedBlocks.push({
                ...b,
                bytes: imgBytes,
              });
            } else {
              resolvedBlocks.push(block);
            }
          }
          const outBytes = await generatePdf(
            {
              ...spec,
              blocks: resolvedBlocks as GeneratePdfSpec["blocks"],
            },
            { limits },
          );
          const insp = await inspectPdf(outBytes, { limits });
          const outputRef = await host.putBytes(outBytes, "application/pdf");
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: insp.pageCount,
              byteLength: outBytes.byteLength,
            },
          };
        }
        case "pdf_diff": {
          const baseRef = String(args["baseFileRef"] ?? "");
          const revRef = String(args["revisedFileRef"] ?? "");
          const [baseBytes, revBytes] = await Promise.all([
            host.getBytes(baseRef),
            host.getBytes(revRef),
          ]);
          const { diffPdfs } = await import("../diff/index.js");
          const diff = await diffPdfs(baseBytes, revBytes, {
            alignPages:
              typeof args["alignPages"] === "boolean"
                ? args["alignPages"]
                : undefined,
            detectNumericChanges:
              typeof args["detectNumericChanges"] === "boolean"
                ? args["detectNumericChanges"]
                : undefined,
            maxChanges:
              typeof args["maxChanges"] === "number"
                ? Math.max(1, Math.min(500, Math.floor(args["maxChanges"])))
                : undefined,
            limits,
          });
          return { ok: true, data: diff };
        }
        case "pdf_optimize": {
          const fileRef = String(args["fileRef"] ?? "");
          const bytes = await host.getBytes(fileRef);
          const res = await optimizePdf(bytes, {
            preset:
              typeof args["preset"] === "string"
                ? (args["preset"] as
                    | "web"
                    | "archive"
                    | "min-size"
                    | "lossless")
                : undefined,
            targetDpi:
              typeof args["targetDpi"] === "number"
                ? Math.max(36, Math.min(600, args["targetDpi"]))
                : undefined,
            allowInvalidateSignatures:
              typeof args["allowInvalidateSignatures"] === "boolean"
                ? args["allowInvalidateSignatures"]
                : undefined,
            limits,
          });
          const outputRef = await host.putBytes(
            res.pdfBytes,
            "application/pdf",
          );
          return {
            ok: true,
            data: {
              outputRef,
              originalByteLength: res.originalByteLength,
              optimizedByteLength: res.optimizedByteLength,
              savingsRatio: res.savingsRatio,
            },
          };
        }
        case "pdf_verify_signatures": {
          const { verifyPdfSignatures } = await import("../sign/index.js");
          const fileRef = String(args["fileRef"] ?? "");
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const bytes = await host.getBytes(fileRef);
          const report = await verifyPdfSignatures(bytes, { password, limits });
          return {
            ok: true,
            data: report,
          };
        }
        case "pdf_embed_ocr": {
          const ocrPages = Array.isArray(args["pages"])
            ? (args["pages"] as Parameters<
                typeof embedOcrTextLayer
              >[1]["pages"])
            : [];
          if (ocrPages.length < 1 || ocrPages.length > 50) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "pdf_embed_ocr requires 1 to 50 pages.",
              true,
              { field: "pages" },
            );
          }
          const fileRef = String(args["fileRef"] ?? "");
          const bytes = await host.getBytes(fileRef);
          const overwriteExisting =
            typeof args["overwriteExisting"] === "boolean"
              ? args["overwriteExisting"]
              : typeof args["skipPagesWithExistingText"] === "boolean"
                ? !args["skipPagesWithExistingText"]
                : undefined;
          const outBytes = await embedOcrTextLayer(bytes, {
            pages: ocrPages,
            overwriteExisting,
            limits,
          });
          const insp = await inspectPdf(outBytes, { limits });
          const outputRef = await host.putBytes(outBytes, "application/pdf");
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: insp.pageCount,
              byteLength: outBytes.byteLength,
            },
          };
        }
        case "pdf_validate_archival": {
          const fileRef = String(args["fileRef"] ?? "");
          const profile: PdfArchivalProfile =
            args["profile"] === "PDF/A-2b" ? "PDF/A-2b" : "PDF/A-2b";
          const bytes = await host.getBytes(fileRef);
          if (args["convert"] === true) {
            const converted = await convertToPdfA(bytes, { profile, limits });
            const outputRef = await host.putBytes(
              converted.pdfBytes,
              "application/pdf",
            );
            return {
              ok: true,
              data: {
                outputRef,
                byteLength: converted.pdfBytes.byteLength,
                report: converted.report,
              },
            };
          }
          const report = await validatePdfArchival(bytes, { profile, limits });
          return {
            ok: true,
            data: report,
          };
        }
        case "pdf_to_markdown": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const doc = await openPdf(bytes, { password, limits });
          try {
            const rawPages = Array.isArray(args["pages"])
              ? (args["pages"] as number[])
              : undefined;
            const reqPages = rawPages?.slice(0, maxPagesPerExtract);
            const startPage =
              typeof args["startPage"] === "number"
                ? Math.max(0, Math.floor(args["startPage"]))
                : 0;
            const endPage =
              typeof args["endPage"] === "number"
                ? Math.min(
                    Math.floor(args["endPage"]),
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  )
                : Math.min(
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  );
            const extractImages = args["extractImages"] === true;
            const { convertPdfToMarkdown } =
              await import("../markdown/index.js");
            const res = await convertPdfToMarkdown(doc, {
              pages: reqPages,
              startPage: reqPages === undefined ? startPage : undefined,
              endPage: reqPages === undefined ? endPage : undefined,
              stripHeadersFooters:
                typeof args["stripHeadersFooters"] === "boolean"
                  ? args["stripHeadersFooters"]
                  : true,
              includeFrontmatter:
                typeof args["includeFrontmatter"] === "boolean"
                  ? args["includeFrontmatter"]
                  : undefined,
              includePageMarkers:
                typeof args["includePageMarkers"] === "boolean"
                  ? args["includePageMarkers"]
                  : true,
              imageMode: extractImages ? "extract" : "placeholder",
            });
            const assetRefs = [];
            if (extractImages) {
              for (const asset of res.assets) {
                const outputRef = await host.putBytes(
                  asset.bytes,
                  asset.mimeType,
                );
                assetRefs.push({
                  assetId: asset.assetId,
                  pageIndex: asset.pageIndex,
                  fileName: asset.fileName,
                  mimeType: asset.mimeType,
                  widthPx: asset.widthPx,
                  heightPx: asset.heightPx,
                  outputRef,
                });
              }
            }
            const charsTruncated = res.markdown.length > maxTextChars;
            const markdown = charsTruncated
              ? res.markdown.slice(0, maxTextChars)
              : res.markdown;
            const lastRenderedPage =
              res.pages[res.pages.length - 1]?.pageIndex ?? startPage;
            const pagesTruncated =
              (rawPages !== undefined &&
                rawPages.length > maxPagesPerExtract) ||
              (reqPages === undefined && lastRenderedPage + 1 < doc.pageCount);
            const nextFromPages =
              rawPages !== undefined && rawPages.length > maxPagesPerExtract
                ? (rawPages[maxPagesPerExtract] ?? null)
                : lastRenderedPage + 1;
            return {
              ok: true,
              data: {
                markdown,
                frontmatter: res.frontmatter,
                pages: res.pages,
                assetRefs: extractImages ? assetRefs : undefined,
                warnings: res.warnings,
                truncated: charsTruncated || pagesTruncated,
                nextPageIndex:
                  charsTruncated || pagesTruncated ? nextFromPages : null,
              },
            };
          } finally {
            await doc.dispose();
          }
        }
        case "pdf_to_html": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const doc = await openPdf(bytes, { password, limits });
          try {
            const rawPages = Array.isArray(args["pages"])
              ? (args["pages"] as number[])
              : undefined;
            const reqPages = rawPages?.slice(0, maxPagesPerExtract);
            const startPage =
              typeof args["startPage"] === "number"
                ? Math.max(0, Math.floor(args["startPage"]))
                : 0;
            const endPage =
              typeof args["endPage"] === "number"
                ? Math.min(
                    Math.floor(args["endPage"]),
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  )
                : Math.min(
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  );
            const extractImages = args["extractImages"] === true;
            const storeAsArtifact = args["storeAsArtifact"] === true;
            const { convertPdfToHtml } = await import("../html/index.js");
            const res = await convertPdfToHtml(doc, {
              pages: reqPages,
              startPage: reqPages === undefined ? startPage : undefined,
              endPage: reqPages === undefined ? endPage : undefined,
              mode:
                args["mode"] === "layout" || args["mode"] === "semantic"
                  ? args["mode"]
                  : undefined,
              standalone:
                typeof args["standalone"] === "boolean"
                  ? args["standalone"]
                  : undefined,
              stripHeadersFooters:
                typeof args["stripHeadersFooters"] === "boolean"
                  ? args["stripHeadersFooters"]
                  : undefined,
              imageMode: extractImages ? "extract" : "placeholder",
            });
            const assetRefs = [];
            if (extractImages) {
              for (const asset of res.assets) {
                const outputRef = await host.putBytes(
                  asset.bytes,
                  asset.mimeType,
                );
                assetRefs.push({
                  assetId: asset.assetId,
                  pageIndex: asset.pageIndex,
                  fileName: asset.fileName,
                  mimeType: asset.mimeType,
                  widthPx: asset.widthPx,
                  heightPx: asset.heightPx,
                  outputRef,
                });
              }
            }
            const oversized = res.html.length > maxTextChars;
            let outputRef: string | undefined;
            if (storeAsArtifact || oversized) {
              outputRef = await host.putBytes(
                new TextEncoder().encode(res.html),
                "text/html",
              );
            }
            const lastRenderedPage =
              res.pages[res.pages.length - 1]?.pageIndex ?? startPage;
            const pagesTruncated =
              (rawPages !== undefined &&
                rawPages.length > maxPagesPerExtract) ||
              (reqPages === undefined && lastRenderedPage + 1 < doc.pageCount);
            const nextFromPages =
              rawPages !== undefined && rawPages.length > maxPagesPerExtract
                ? (rawPages[maxPagesPerExtract] ?? null)
                : lastRenderedPage + 1;
            return {
              ok: true,
              data: {
                html: oversized
                  ? res.html.slice(0, maxTextChars)
                  : storeAsArtifact
                    ? undefined
                    : res.html,
                outputRef,
                css: res.css,
                pageCount: res.pageCount,
                assetRefs: extractImages ? assetRefs : undefined,
                warnings: res.warnings,
                truncated: oversized || pagesTruncated,
                nextPageIndex:
                  oversized || pagesTruncated ? nextFromPages : null,
              },
            };
          } finally {
            await doc.dispose();
          }
        }
        case "pdf_to_latex": {
          const bytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const doc = await openPdf(bytes, { password, limits });
          try {
            const rawPages = Array.isArray(args["pages"])
              ? (args["pages"] as number[])
              : undefined;
            const reqPages = rawPages?.slice(0, maxPagesPerExtract);
            const startPage =
              typeof args["startPage"] === "number"
                ? Math.max(0, Math.floor(args["startPage"]))
                : 0;
            const endPage =
              typeof args["endPage"] === "number"
                ? Math.min(
                    Math.floor(args["endPage"]),
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  )
                : Math.min(
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  );
            const extractImages = args["extractImages"] === true;
            const storeAsArtifact = args["storeAsArtifact"] === true;
            const { convertPdfToLatex } = await import("../latex/index.js");
            const res = await convertPdfToLatex(doc, {
              pages: reqPages,
              startPage: reqPages === undefined ? startPage : undefined,
              endPage: reqPages === undefined ? endPage : undefined,
              includePreamble:
                typeof args["includePreamble"] === "boolean"
                  ? args["includePreamble"]
                  : undefined,
              documentClass:
                args["documentClass"] === "article" ||
                args["documentClass"] === "report" ||
                args["documentClass"] === "book"
                  ? args["documentClass"]
                  : undefined,
              tableStyle:
                args["tableStyle"] === "tabular" ||
                args["tableStyle"] === "booktabs"
                  ? args["tableStyle"]
                  : undefined,
              stripHeadersFooters:
                typeof args["stripHeadersFooters"] === "boolean"
                  ? args["stripHeadersFooters"]
                  : true,
              imageMode: extractImages ? "extract" : "placeholder",
            });
            const assetRefs = [];
            if (extractImages) {
              for (const asset of res.assets) {
                const outputRef = await host.putBytes(
                  asset.bytes,
                  asset.mimeType,
                );
                assetRefs.push({
                  assetId: asset.assetId,
                  pageIndex: asset.pageIndex,
                  fileName: asset.fileName,
                  mimeType: asset.mimeType,
                  widthPx: asset.widthPx,
                  heightPx: asset.heightPx,
                  outputRef,
                });
              }
            }
            const oversized = res.latex.length > maxTextChars;
            let outputRef: string | undefined;
            if (storeAsArtifact || oversized) {
              outputRef = await host.putBytes(
                new TextEncoder().encode(res.latex),
                "application/x-latex",
              );
            }
            const lastRenderedPage =
              res.pages[res.pages.length - 1]?.pageIndex ?? startPage;
            const pagesTruncated =
              (rawPages !== undefined &&
                rawPages.length > maxPagesPerExtract) ||
              (reqPages === undefined && lastRenderedPage + 1 < doc.pageCount);
            const nextFromPages =
              rawPages !== undefined && rawPages.length > maxPagesPerExtract
                ? (rawPages[maxPagesPerExtract] ?? null)
                : lastRenderedPage + 1;
            return {
              ok: true,
              data: {
                latex: oversized
                  ? res.latex.slice(0, maxTextChars)
                  : storeAsArtifact
                    ? undefined
                    : res.latex,
                outputRef,
                preamble: res.preamble,
                pages: res.pages,
                assetRefs: extractImages ? assetRefs : undefined,
                warnings: res.warnings,
                isBestEffortReflow: res.isBestEffortReflow,
                truncated: oversized || pagesTruncated,
                nextPageIndex:
                  oversized || pagesTruncated ? nextFromPages : null,
              },
            };
          } finally {
            await doc.dispose();
          }
        }
        case "latex_to_pdf": {
          const latex = String(args["latex"] ?? "");
          if (latex.length === 0 || latex.length > 2_097_152) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "latex_to_pdf requires latex between 1 and 2,097,152 chars.",
              true,
            );
          }
          const resolvedAssets = await resolveImageRefsRecord(
            host,
            args["imageRefs"],
            maxInputBytes,
          );
          const { convertLatexToPdfWithReport } =
            await import("../latex/index.js");
          const result = await convertLatexToPdfWithReport(latex, {
            title:
              typeof args["title"] === "string" ? args["title"] : undefined,
            documentClass:
              args["documentClass"] === "article" ||
              args["documentClass"] === "report" ||
              args["documentClass"] === "book"
                ? args["documentClass"]
                : undefined,
            pageSize: args["pageSize"] as GeneratePdfSpec["pageSize"],
            orientation: args["orientation"] as GeneratePdfSpec["orientation"],
            marginsPt: args["marginsPt"] as GeneratePdfSpec["marginsPt"],
            headerText:
              typeof args["headerText"] === "string"
                ? args["headerText"]
                : undefined,
            footerText:
              typeof args["footerText"] === "string"
                ? args["footerText"]
                : undefined,
            strictMode:
              typeof args["strictMode"] === "boolean"
                ? args["strictMode"]
                : undefined,
            assets: resolvedAssets,
            archivalProfile:
              args["archivalProfile"] === "PDF/A-2b" ? "PDF/A-2b" : undefined,
            limits,
          });
          const outputRef = await host.putBytes(
            result.pdfBytes,
            "application/pdf",
          );
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: result.pageCount,
              byteLength: result.pdfBytes.byteLength,
              diagnostics: result.diagnostics,
              warnings: result.warnings,
            },
          };
        }
        case "mdx_to_pdf": {
          const mdx = String(args["mdx"] ?? "");
          if (mdx.length === 0 || mdx.length > 2_097_152) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              "mdx_to_pdf requires mdx between 1 and 2,097,152 chars.",
              true,
            );
          }
          const rawPageSize = args["pageSize"];
          if (
            rawPageSize !== undefined &&
            rawPageSize !== "A4" &&
            rawPageSize !== "Letter" &&
            rawPageSize !== "Legal" &&
            rawPageSize !== "A3" &&
            rawPageSize !== "A5"
          ) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              `Invalid pageSize "${String(rawPageSize)}".`,
              true,
            );
          }
          const rawPolicy = args["expressionPolicy"];
          if (
            rawPolicy !== undefined &&
            rawPolicy !== "inert-text" &&
            rawPolicy !== "strip" &&
            rawPolicy !== "reject"
          ) {
            throw new PdfError(
              "PDF1006_INVALID_TOOL_ARGS",
              "runtime",
              `Invalid expressionPolicy "${String(rawPolicy)}".`,
              true,
            );
          }
          const { convertMdxToPdfWithReport } = await import("../mdx/index.js");
          const result = await convertMdxToPdfWithReport(mdx, {
            pageSize: rawPageSize,
            expressionPolicy: rawPolicy,
            includeFrontmatterHeader:
              typeof args["includeFrontmatterHeader"] === "boolean"
                ? args["includeFrontmatterHeader"]
                : undefined,
            limits,
          });
          const outputRef = await host.putBytes(
            result.bytes,
            "application/pdf",
          );
          return {
            ok: true,
            data: {
              outputRef,
              pageCount: result.pageCount,
              byteLength: result.bytes.byteLength,
              frontmatter: result.frontmatter,
              warnings: result.warnings,
            },
          };
        }
        case "pdf_to_mdx": {
          const pdfBytes = await host.getBytes(String(args["fileRef"] ?? ""));
          const password =
            typeof args["password"] === "string" ? args["password"] : undefined;
          const doc = await openPdf(pdfBytes, { password, limits });
          try {
            const startPage =
              typeof args["startPage"] === "number"
                ? Math.max(0, Math.floor(args["startPage"]))
                : 0;
            const endPage =
              typeof args["endPage"] === "number"
                ? Math.min(
                    Math.floor(args["endPage"]),
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  )
                : Math.min(
                    startPage + maxPagesPerExtract - 1,
                    Math.max(0, doc.pageCount - 1),
                  );
            const { convertPdfToMdx } = await import("../mdx/index.js");
            const result = await convertPdfToMdx(doc, {
              includeFrontmatter:
                typeof args["includeFrontmatter"] === "boolean"
                  ? args["includeFrontmatter"]
                  : undefined,
              startPage,
              endPage,
              limits,
            });
            const charTruncated = result.mdx.length > maxTextChars;
            const pageTruncated = endPage + 1 < doc.pageCount;
            const mdx = charTruncated
              ? result.mdx.slice(0, maxTextChars)
              : result.mdx;
            return {
              ok: true,
              data: {
                mdx,
                frontmatter: result.frontmatter,
                warnings: result.warnings,
                truncated: charTruncated || pageTruncated,
                nextPageIndex: pageTruncated ? endPage + 1 : null,
              },
            };
          } finally {
            await doc.dispose();
          }
        }
        default:
          throw new PdfError(
            "PDF1006_INVALID_TOOL_ARGS",
            "runtime",
            `Unknown PDF tool: ${toolName}`,
            true,
          );
      }
    } catch (err) {
      if (err instanceof PdfError) {
        return {
          ok: false,
          error: {
            code: err.code,
            domain: err.domain,
            recoverable: err.recoverable,
            message: err.message,
            details: err.details,
          },
        };
      }
      return {
        ok: false,
        error: {
          code: "PDF1004_WASM_TRAP",
          domain: "runtime",
          recoverable: false,
          message: err instanceof Error ? err.message : String(err),
        },
      };
    }
  };
}

export function toGeminiTools(
  defs: readonly PdfToolDefinition[] = PDF_TOOL_DEFINITIONS,
) {
  return defs.map((t) => ({
    name: t.name,
    description: t.description,
    parametersJsonSchema: t.inputSchema,
  }));
}

export function toOpenAiTools(
  defs: readonly PdfToolDefinition[] = PDF_TOOL_DEFINITIONS,
) {
  return defs.map((t) => ({
    type: "function" as const,
    function: {
      name: t.name,
      description: t.description,
      parameters: t.inputSchema,
    },
  }));
}

export function toAnthropicTools(
  defs: readonly PdfToolDefinition[] = PDF_TOOL_DEFINITIONS,
) {
  return defs.map((t) => ({
    name: t.name,
    description: t.description,
    input_schema: t.inputSchema,
  }));
}

const READ_ONLY_TOOLS = new Set([
  "pdf_inspect",
  "pdf_extract_outline",
  "pdf_extract_text",
  "pdf_search",
  "pdf_extract_tables",
  "pdf_to_markdown",
  "pdf_to_mdx",
  "pdf_to_html",
  "pdf_to_latex",
  "pdf_get_form_fields",
  "pdf_render_pages",
  "pdf_diff",
  "pdf_verify_signatures",
  "pdf_validate_archival",
]);

export function toMcpTools(
  defs: readonly PdfToolDefinition[] = PDF_TOOL_DEFINITIONS,
) {
  return defs.map((t) => {
    const readOnlyHint = READ_ONLY_TOOLS.has(t.name);
    return {
      name: t.name,
      description: t.description,
      inputSchema: t.inputSchema,
      annotations: {
        readOnlyHint,
        destructiveHint:
          !readOnlyHint &&
          t.name !== "pdf_generate" &&
          t.name !== "pdf_convert_html" &&
          t.name !== "latex_to_pdf" &&
          t.name !== "mdx_to_pdf",
        idempotentHint: readOnlyHint,
      },
    };
  });
}
