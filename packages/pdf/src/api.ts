import {
  PdfError,
  type AcroFormField,
  type ApplyEditsOptions,
  type ConvertPdfAOptions,
  type CreateFormFieldsOptions,
  type EmbedOcrOptions,
  type EmbedPdfPagesOptions,
  type ExtractTablesOptions,
  type ExtractTextOptions,
  type FillFormOptions,
  type FontLoader,
  type FontSource,
  type GeneratePdfSpec,
  type MergePdfOptions,
  type OptimizePdfOptions,
  type OptimizePdfResult,
  type PageRangeSpec,
  type PdfAnnotationRecord,
  type PdfArchivalProfile,
  type PdfArchivalReport,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfEncryptionOptions,
  type PdfInput,
  type PdfInspection,
  type PdfLayerInfo,
  type PdfMetadata,
  type PdfOpenOptions,
  type PdfOutlineNode,
  type PdfPageBoxes,
  type PdfPageImageInfo,
  type PdfPageRotation,
  type PdfPageText,
  type PdfPathBuilder,
  type PdfSearchMatch,
  type PdfTable,
  type PdfTextMetrics,
  type PdfVectorDrawOp,
  type PdfWasmInitOptions,
  type PdfWindingRule,
  type SearchTextOptions,
  type SetMetadataOptions,
  type SplitPdfOptions,
} from "./types.js";
import { normalizePdfInput, setCoreWasmSource } from "./wasm-bridge.js";
import {
  assertHandleActive,
  broadcastWorkerInit,
  markHandleDisposed,
  markHandlePinned,
  schedulePdfOp,
  setHandleBytes,
} from "./worker-scheduler.js";

export { configurePdfRuntime, disposePdfWorkers } from "./worker-scheduler.js";

export async function initPdfWasm(options?: PdfWasmInitOptions): Promise<void> {
  setCoreWasmSource(options);
  await broadcastWorkerInit();
}

function serializeFonts(
  fonts?: Readonly<Record<string, FontSource>>,
): Record<string, number[]> | undefined {
  if (fonts === undefined) {
    return undefined;
  }
  const out: Record<string, number[]> = {};
  for (const [k, v] of Object.entries(fonts)) {
    const u8 = v instanceof Uint8Array ? v : new Uint8Array(v);
    out[k] = Array.from(u8);
  }
  return out;
}

async function withFontLoaderRetry<T>(
  fonts: Readonly<Record<string, FontSource>> | undefined,
  fontLoader: FontLoader | undefined,
  run: (mergedFonts: Record<string, number[]> | undefined) => Promise<T>,
): Promise<T> {
  let merged = serializeFonts(fonts);
  try {
    return await run(merged);
  } catch (err) {
    if (
      err instanceof PdfError &&
      err.code === "PDF4003_FONT_MISSING_GLYPH" &&
      fontLoader !== undefined
    ) {
      const fontName = String(err.details["fontName"] ?? "default");
      const sample = String(err.details["sample"] ?? "");
      const loaded = await fontLoader(fontName, sample);
      if (loaded !== null) {
        const u8 =
          loaded instanceof Uint8Array ? loaded : new Uint8Array(loaded);
        merged = { ...merged, [fontName]: Array.from(u8) };
        return await run(merged);
      }
    }
    throw err;
  }
}

const handleFinalizationRegistry =
  typeof FinalizationRegistry === "function"
    ? new FinalizationRegistry((handleId: number) => {
        markHandleDisposed(handleId);
        void schedulePdfOp("close", { handleId }, 2).catch(() => undefined);
      })
    : null;

function createDocumentHandle(
  handleId: number,
  pageCount: number,
): PdfDocumentHandle {
  let disposed = false;
  const finalizationToken = { handleId };

  const ensureActive = (): void => {
    if (disposed) {
      throw new PdfError(
        "PDF1008_HANDLE_DISPOSED",
        "runtime",
        `PDF document handle ${handleId} has been disposed.`,
        false,
        { handleId },
      );
    }
    assertHandleActive(handleId);
  };

  const handle: PdfDocumentHandle = {
    id: String(handleId),
    get pageCount(): number {
      return pageCount;
    },
    async inspect(options?: PdfCallOptions): Promise<PdfInspection> {
      ensureActive();
      return schedulePdfOp<PdfInspection>(
        "inspect",
        { handleId },
        2,
        options?.signal,
      );
    },
    async extractOutline(
      options?: PdfCallOptions,
    ): Promise<readonly PdfOutlineNode[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfOutlineNode[]>(
        "outline",
        { handleId },
        2,
        options?.signal,
      );
    },
    async extractText(
      options?: ExtractTextOptions,
    ): Promise<readonly PdfPageText[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfPageText[]>(
        "extractText",
        {
          handleId,
          options: {
            pages: options?.pages,
            startPage: options?.startPage,
            endPage: options?.endPage,
            includeSpans: options?.includeSpans,
            normalizeNfc: options?.normalizeNfc,
          },
        },
        2,
        options?.signal,
      );
    },
    async search(
      options: SearchTextOptions,
    ): Promise<readonly PdfSearchMatch[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfSearchMatch[]>(
        "search",
        {
          handleId,
          options: {
            query: options.query,
            pages: options.pages,
            caseSensitive: options.caseSensitive,
            diacriticInsensitive: options.diacriticInsensitive,
            wholeWord: options.wholeWord,
            maxMatches: options.maxMatches,
          },
        },
        2,
        options.signal,
      );
    },
    async extractTables(
      options?: ExtractTablesOptions,
    ): Promise<readonly PdfTable[]> {
      ensureActive();
      const raw = await schedulePdfOp<PdfTable[]>(
        "extractTables",
        {
          handleId,
          options: {
            pages: options?.pages,
            csvFormulaGuard: options?.csvFormulaGuard,
          },
        },
        2,
        options?.signal,
      );
      return raw.map((t) => ({
        ...t,
        markdown: options?.includeMarkdown === false ? undefined : t.markdown,
        csv: options?.includeCsv === false ? undefined : t.csv,
      }));
    },
    async getFormFields(
      options?: PdfCallOptions,
    ): Promise<readonly AcroFormField[]> {
      ensureActive();
      return schedulePdfOp<readonly AcroFormField[]>(
        "getFields",
        { handleId },
        2,
        options?.signal,
      );
    },
    async getAnnotations(
      options?: PdfCallOptions & {
        readonly pages?: readonly number[] | undefined;
      },
    ): Promise<readonly PdfAnnotationRecord[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfAnnotationRecord[]>(
        "getAnnotations",
        {
          handleId,
          options: { pages: options?.pages },
        },
        2,
        options?.signal,
      );
    },
    async getPageImages(
      options?: PdfCallOptions & {
        readonly pages?: readonly number[] | undefined;
      },
    ): Promise<readonly PdfPageImageInfo[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfPageImageInfo[]>(
        "getPageImages",
        {
          handleId,
          options: { pages: options?.pages },
        },
        2,
        options?.signal,
      );
    },
    async fillForm(options: FillFormOptions): Promise<Uint8Array> {
      ensureActive();
      return withFontLoaderRetry(options.fonts, options.fontLoader, (fonts) =>
        schedulePdfOp<Uint8Array>(
          "fillForm",
          {
            handleId,
            options: {
              values: options.values,
              flatten: options.flatten,
              fonts,
            },
          },
          2,
          options.signal,
        ),
      );
    },
    async optimizePdf(
      options?: OptimizePdfOptions,
    ): Promise<OptimizePdfResult> {
      ensureActive();
      const res = await schedulePdfOp<{
        readonly bytes: Uint8Array;
        readonly meta: {
          readonly originalByteLength: number;
          readonly optimizedByteLength: number;
          readonly savingsRatio: number;
          readonly deduplicatedStreams: number;
          readonly downsampledImages: number;
          readonly prunedObjects: number;
        };
      }>(
        "optimizePdf",
        {
          handleId,
          options: options ?? {},
        },
        2,
        options?.signal,
      );
      return {
        pdfBytes: res.bytes,
        originalByteLength: res.meta.originalByteLength,
        optimizedByteLength: res.meta.optimizedByteLength,
        savingsRatio: res.meta.savingsRatio,
        deduplicatedStreams: res.meta.deduplicatedStreams,
        downsampledImages: res.meta.downsampledImages,
        prunedObjects: res.meta.prunedObjects,
      };
    },
    async getLayers(
      options?: PdfCallOptions,
    ): Promise<readonly PdfLayerInfo[]> {
      ensureActive();
      return schedulePdfOp<readonly PdfLayerInfo[]>(
        "getLayers",
        { handleId },
        2,
        options?.signal,
      );
    },
    async embedOcrTextLayer(options: EmbedOcrOptions): Promise<Uint8Array> {
      ensureActive();
      return schedulePdfOp<Uint8Array>(
        "embedOcr",
        {
          handleId,
          options: {
            pages: options.pages,
            overwriteExisting: options.overwriteExisting,
            preserveSignatures: options.preserveSignatures,
            fontFamily: options.fontFamily,
          },
        },
        2,
        options.signal,
      );
    },
    async validateArchival(
      options?: PdfCallOptions & {
        readonly profile?: PdfArchivalProfile | undefined;
      },
    ): Promise<PdfArchivalReport> {
      ensureActive();
      return schedulePdfOp<PdfArchivalReport>(
        "validateArchival",
        { handleId, options: { profile: options?.profile } },
        2,
        options?.signal,
      );
    },
    async convertToPdfA(options?: ConvertPdfAOptions): Promise<{
      readonly pdfBytes: Uint8Array;
      readonly report: PdfArchivalReport;
    }> {
      ensureActive();
      const res = await schedulePdfOp<{
        readonly bytes: Uint8Array;
        readonly meta: PdfArchivalReport;
      }>(
        "convertToPdfA",
        {
          handleId,
          options: {
            profile: options?.profile,
            srgbProfile: options?.srgbProfile,
            stripDisallowedActions: options?.stripDisallowedActions,
          },
        },
        2,
        options?.signal,
      );
      return { pdfBytes: res.bytes, report: res.meta };
    },
    async applyEditsAndExport(options: ApplyEditsOptions): Promise<Uint8Array> {
      ensureActive();
      const serializedAnnotations = options.annotations?.map((ann) =>
        ann.kind === "image" || ann.kind === "signature"
          ? {
              ...ann,
              imageBytes:
                ann.imageBytes !== undefined
                  ? Array.from(ann.imageBytes)
                  : undefined,
            }
          : ann,
      );
      const serializedImageReplacements = options.imageReplacements?.map(
        (rep) => ({
          ...rep,
          imageBytes: Array.from(rep.imageBytes),
        }),
      );
      return withFontLoaderRetry(options.fonts, options.fontLoader, (fonts) =>
        schedulePdfOp<Uint8Array>(
          "applyEdits",
          {
            handleId,
            options: {
              pageOrder: options.pageOrder,
              pageRotations: options.pageRotations,
              annotations: serializedAnnotations,
              deleteAnnotationIds: options.deleteAnnotationIds,
              imageReplacements: serializedImageReplacements,
              metadata: options.metadata,
              redactions: options.redactions,
              contentPatches: options.contentPatches,
              formValues: options.formValues,
              saveMode: options.saveMode,
              flatten: options.flatten,
              subsetFonts: options.subsetFonts,
              stripDangerousActions: options.stripDangerousActions,
              fonts,
            },
          },
          2,
          options.signal,
        ),
      );
    },
    async authenticate(
      password: string,
      options?: PdfCallOptions,
    ): Promise<PdfInspection> {
      ensureActive();
      return schedulePdfOp<PdfInspection>(
        "authenticate",
        { handleId, password },
        2,
        options?.signal,
      );
    },
    async reloadFromBytes(
      bytes: PdfInput,
      options?: PdfOpenOptions,
    ): Promise<PdfInspection> {
      ensureActive();
      const raw = await normalizePdfInput(bytes);
      const reloaded = await schedulePdfOp<{
        readonly handleId: number;
        readonly pageCount: number;
      }>(
        "reload",
        {
          handleId,
          bytes: raw,
          options: {
            password: options?.password,
            allowEncryptedInspect: options?.allowEncryptedInspect,
            limits: options?.limits,
          },
        },
        2,
        options?.signal,
      );
      setHandleBytes(handleId, raw);
      pageCount = reloaded.pageCount;
      return this.inspect(options);
    },
    async dispose(): Promise<void> {
      if (disposed) {
        return;
      }
      disposed = true;
      handleFinalizationRegistry?.unregister(finalizationToken);
      markHandleDisposed(handleId);
      await schedulePdfOp("close", { handleId }, 2).catch(() => undefined);
    },
    async [Symbol.asyncDispose](): Promise<void> {
      await this.dispose();
    },
  };
  handleFinalizationRegistry?.register(handle, handleId, finalizationToken);
  return handle;
}

export async function openPdf(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<PdfDocumentHandle> {
  const transferInput = options?.transferInput === true;
  let bytes: Uint8Array;
  if (transferInput && input instanceof Uint8Array) {
    bytes =
      input.byteOffset === 0 && input.byteLength === input.buffer.byteLength
        ? input
        : new Uint8Array(
            input.buffer,
            input.byteOffset,
            input.byteLength,
          ).slice();
  } else if (transferInput && input instanceof ArrayBuffer) {
    bytes = new Uint8Array(input);
  } else {
    bytes = await normalizePdfInput(input);
  }
  const cachedBytes = transferInput ? bytes.slice() : bytes;
  const opened = await schedulePdfOp<{
    readonly handleId: number;
    readonly pageCount: number;
  }>(
    "open",
    {
      bytes,
      transferInput,
      options: {
        password: options?.password,
        allowEncryptedInspect: options?.allowEncryptedInspect,
        limits: options?.limits,
      },
    },
    2,
    options?.signal,
  );
  markHandlePinned(opened.handleId, 0);
  setHandleBytes(opened.handleId, cachedBytes);
  return createDocumentHandle(opened.handleId, opened.pageCount);
}

async function withTempDoc<T>(
  input: PdfInput,
  options: PdfOpenOptions | undefined,
  fn: (doc: PdfDocumentHandle) => Promise<T>,
): Promise<T> {
  const doc = await openPdf(input, options);
  try {
    return await fn(doc);
  } finally {
    await doc.dispose();
  }
}

export async function inspectPdf(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<PdfInspection> {
  return withTempDoc(input, options, (doc) => doc.inspect(options));
}

export async function extractOutline(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<readonly PdfOutlineNode[]> {
  return withTempDoc(input, options, (doc) => doc.extractOutline(options));
}

export async function extractText(
  input: PdfInput,
  options?: PdfOpenOptions & ExtractTextOptions,
): Promise<readonly PdfPageText[]> {
  return withTempDoc(input, options, (doc) => doc.extractText(options));
}

export async function searchText(
  input: PdfInput,
  options: PdfOpenOptions & SearchTextOptions,
): Promise<readonly PdfSearchMatch[]> {
  return withTempDoc(input, options, (doc) => doc.search(options));
}

export async function extractTables(
  input: PdfInput,
  options?: PdfOpenOptions & ExtractTablesOptions,
): Promise<readonly PdfTable[]> {
  return withTempDoc(input, options, (doc) => doc.extractTables(options));
}

export async function splitPdf(
  input: PdfInput,
  ranges: readonly PageRangeSpec[],
  options?: PdfOpenOptions & SplitPdfOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "split",
      {
        handleId: Number(doc.id),
        options: {
          ranges,
          preserveOutline: options?.preserveOutline,
          stripDangerousActions: options?.stripDangerousActions,
        },
      },
      2,
      options?.signal,
    ),
  );
}

export async function mergePdfs(
  inputs: readonly PdfInput[],
  options?: MergePdfOptions,
): Promise<Uint8Array> {
  const handles: PdfDocumentHandle[] = [];
  try {
    for (const inp of inputs) {
      handles.push(
        await openPdf(inp, {
          signal: options?.signal,
          limits: options?.limits,
        }),
      );
    }
    return await schedulePdfOp<Uint8Array>(
      "merge",
      {
        handleIds: handles.map((h) => Number(h.id)),
        options: {
          formConflictPolicy: options?.formConflictPolicy,
          bookmarkTitles: options?.bookmarkTitles,
          stripDangerousActions: options?.stripDangerousActions,
        },
      },
      2,
      options?.signal,
    );
  } finally {
    await Promise.all(handles.map((h) => h.dispose()));
  }
}

export async function reorderPages(
  input: PdfInput,
  pageOrder: readonly number[],
  options?: PdfOpenOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "reorder",
      {
        handleId: Number(doc.id),
        options: { order: pageOrder },
      },
      2,
      options?.signal,
    ),
  );
}

export async function rotatePages(
  input: PdfInput,
  rotations: Readonly<Record<number, PdfPageRotation>>,
  options?: PdfOpenOptions,
): Promise<Uint8Array> {
  const list = Object.entries(rotations).map(([idx, degrees]) => ({
    pageIndex: Number(idx),
    degrees,
  }));
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "rotate",
      {
        handleId: Number(doc.id),
        options: { rotations: list },
      },
      2,
      options?.signal,
    ),
  );
}

export async function insertBlankPages(
  input: PdfInput,
  indices: readonly number[],
  options?: PdfOpenOptions,
): Promise<Uint8Array> {
  if (indices.length === 0) {
    return normalizePdfInput(input);
  }
  const sortedDesc = [...indices].sort((a, b) => b - a);
  let currentBytes = await normalizePdfInput(input);
  for (const afterPageIndex of sortedDesc) {
    if (!Number.isInteger(afterPageIndex) || afterPageIndex < 0) {
      throw new PdfError(
        "PDF3001_PAGE_OUT_OF_RANGE",
        "manipulate",
        `Page index ${afterPageIndex} is out of range.`,
        true,
        { pageIndex: afterPageIndex },
      );
    }
    currentBytes = await withTempDoc(currentBytes, options, (doc) =>
      schedulePdfOp<Uint8Array>(
        "insertBlank",
        {
          handleId: Number(doc.id),
          options: {
            afterPageIndex,
            count: 1,
          },
        },
        2,
        options?.signal,
      ),
    );
  }
  return currentBytes;
}

export async function deletePages(
  input: PdfInput,
  indices: readonly number[],
  options?: PdfOpenOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "deletePages",
      {
        handleId: Number(doc.id),
        options: { pages: indices },
      },
      2,
      options?.signal,
    ),
  );
}

export async function getFormFields(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<readonly AcroFormField[]> {
  return withTempDoc(input, options, (doc) => doc.getFormFields(options));
}

export async function getAnnotations(
  input: PdfInput,
  options?: PdfOpenOptions & { readonly pages?: readonly number[] | undefined },
): Promise<readonly PdfAnnotationRecord[]> {
  return withTempDoc(input, options, (doc) => doc.getAnnotations(options));
}

export async function getPageImages(
  input: PdfInput,
  options?: PdfOpenOptions & { readonly pages?: readonly number[] | undefined },
): Promise<readonly PdfPageImageInfo[]> {
  return withTempDoc(input, options, (doc) => doc.getPageImages(options));
}

export async function fillForm(
  input: PdfInput,
  options: PdfOpenOptions & FillFormOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) => doc.fillForm(options));
}

export async function optimizePdf(
  input: PdfInput,
  options?: PdfOpenOptions & OptimizePdfOptions,
): Promise<OptimizePdfResult> {
  return withTempDoc(input, options, (doc) => doc.optimizePdf(options));
}

export async function getLayers(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<readonly PdfLayerInfo[]> {
  return withTempDoc(input, options, (doc) => doc.getLayers(options));
}

export async function embedOcrTextLayer(
  input: PdfInput,
  options: PdfOpenOptions & EmbedOcrOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) => doc.embedOcrTextLayer(options));
}

export async function validatePdfArchival(
  input: PdfInput,
  options?: PdfOpenOptions & {
    readonly profile?: PdfArchivalProfile | undefined;
  },
): Promise<PdfArchivalReport> {
  return withTempDoc(input, options, (doc) => doc.validateArchival(options));
}

export async function convertToPdfA(
  input: PdfInput,
  options?: ConvertPdfAOptions,
): Promise<{
  readonly pdfBytes: Uint8Array;
  readonly report: PdfArchivalReport;
}> {
  return withTempDoc(input, options, (doc) => doc.convertToPdfA(options));
}

export async function generatePdfWithMeta(
  spec: GeneratePdfSpec,
  options?: PdfCallOptions,
): Promise<{ readonly pdfBytes: Uint8Array; readonly pageCount: number }> {
  const mapBlock = (b: GeneratePdfSpec["blocks"][number]): unknown => {
    if (b.kind === "keyValue") {
      return {
        kind: "keyValue",
        items: b.items.map((it) => ({ key: it.label, value: it.value })),
        pagination: b.pagination,
      };
    }
    if (b.kind === "box") {
      return {
        ...b,
        children: b.children.map(mapBlock),
      };
    }
    if (b.kind === "image") {
      return {
        ...b,
        bytes: Array.from(b.bytes),
        bytesLen: b.bytes.byteLength,
      };
    }
    return b;
  };
  const mappedBlocks = spec.blocks.map(mapBlock);

  return withFontLoaderRetry(spec.fonts, spec.fontLoader, (fonts) =>
    schedulePdfOp<{
      readonly pdfBytes: Uint8Array;
      readonly pageCount: number;
    }>(
      "generateWithMeta",
      {
        spec: {
          title: spec.title,
          metadata: spec.metadata,
          pageSize: spec.pageSize,
          orientation: spec.orientation,
          marginsPt: spec.marginsPt,
          headerText: spec.headerText,
          footerText: spec.footerText,
          pagination: spec.pagination,
          blocks: mappedBlocks,
          extGStates: spec.extGStates,
          shadings: spec.shadings,
          patterns: spec.patterns?.map((pat) =>
            pat.kind === "image"
              ? { ...pat, imageBytes: Array.from(pat.imageBytes) }
              : pat,
          ),
          formXObjects: spec.formXObjects,
          subsetFonts: spec.subsetFonts,
          fonts,
        },
      },
      2,
      options?.signal,
    ),
  );
}

export async function generatePdf(
  spec: GeneratePdfSpec,
  options?: PdfCallOptions,
): Promise<Uint8Array> {
  const res = await generatePdfWithMeta(spec, options);
  return res.pdfBytes;
}

export function createPdfPath(): PdfPathBuilder {
  const segments: string[] = [];
  const builder: PdfPathBuilder = {
    moveTo(x: number, y: number): PdfPathBuilder {
      segments.push(`M ${x} ${y}`);
      return builder;
    },
    lineTo(x: number, y: number): PdfPathBuilder {
      segments.push(`L ${x} ${y}`);
      return builder;
    },
    cubicCurveTo(
      cx1: number,
      cy1: number,
      cx2: number,
      cy2: number,
      x: number,
      y: number,
    ): PdfPathBuilder {
      segments.push(`C ${cx1} ${cy1} ${cx2} ${cy2} ${x} ${y}`);
      return builder;
    },
    quadraticCurveTo(
      cx: number,
      cy: number,
      x: number,
      y: number,
    ): PdfPathBuilder {
      segments.push(`Q ${cx} ${cy} ${x} ${y}`);
      return builder;
    },
    closePath(): PdfPathBuilder {
      segments.push("Z");
      return builder;
    },
    svgPath(d: string): PdfPathBuilder {
      if (d.trim().length > 0) {
        segments.push(d.trim());
      }
      return builder;
    },
    toSvgPathData(): string {
      return segments.join(" ");
    },
    fill(options?: {
      readonly color?: string | undefined;
      readonly windingRule?: PdfWindingRule | undefined;
      readonly extGStateId?: string | undefined;
    }): PdfVectorDrawOp {
      return {
        pathData: segments.join(" "),
        fillColor: options?.color ?? "#000000",
        windingRule: options?.windingRule,
        extGStateId: options?.extGStateId,
      };
    },
    stroke(options?: {
      readonly color?: string | undefined;
      readonly strokeWidthPt?: number | undefined;
      readonly extGStateId?: string | undefined;
    }): PdfVectorDrawOp {
      return {
        pathData: segments.join(" "),
        strokeColor: options?.color ?? "#000000",
        strokeWidthPt: options?.strokeWidthPt ?? 1,
        extGStateId: options?.extGStateId,
      };
    },
  };
  return builder;
}

export function drawSvgPath(
  pathData: string,
  options?: Omit<PdfVectorDrawOp, "pathData">,
): PdfVectorDrawOp {
  return {
    pathData,
    ...options,
  };
}

export async function measureText(
  text: string,
  options: {
    readonly fontSizePt: number;
    readonly font?: FontSource | undefined;
    readonly signal?: AbortSignal | undefined;
  },
): Promise<PdfTextMetrics> {
  const fontBytes =
    options.font !== undefined
      ? options.font instanceof Uint8Array
        ? options.font
        : new Uint8Array(options.font)
      : undefined;
  return schedulePdfOp<PdfTextMetrics>(
    "measureText",
    {
      fontBytes,
      options: {
        text,
        fontSizePt: options.fontSizePt,
      },
    },
    2,
    options.signal,
  );
}

export async function widthOfTextAtSize(
  text: string,
  fontSizePt: number,
  font?: FontSource,
): Promise<number> {
  const metrics = await measureText(text, { fontSizePt, font });
  return metrics.widthPt;
}

export async function heightAtSize(
  fontSizePt: number,
  font?: FontSource,
): Promise<number> {
  const metrics = await measureText("Mg", { fontSizePt, font });
  return metrics.heightPt;
}

export async function sizeAtWidth(
  text: string,
  maxWidthPt: number,
  font?: FontSource,
): Promise<number> {
  const refSize = 100;
  const refWidth = await widthOfTextAtSize(text, refSize, font);
  if (refWidth <= 0) {
    return 12;
  }
  return (maxWidthPt / refWidth) * refSize;
}

export async function sizeAtHeight(
  maxHeightPt: number,
  font?: FontSource,
): Promise<number> {
  const refSize = 100;
  const refHeight = await heightAtSize(refSize, font);
  if (refHeight <= 0) {
    return maxHeightPt;
  }
  return (maxHeightPt / refHeight) * refSize;
}

export async function getMetadata(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<PdfMetadata> {
  const insp = await inspectPdf(input, options);
  return insp.metadata;
}

export async function setMetadata(
  input: PdfInput,
  options: SetMetadataOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "setMetadata",
      {
        handleId: Number(doc.id),
        options: {
          title: options.title,
          author: options.author,
          subject: options.subject,
          keywords: options.keywords,
          creator: options.creator,
          producer: options.producer,
          creationDate: options.creationDate,
          modDate: options.modDate,
          trapped: options.trapped,
          language: options.language,
          incremental: options.incremental,
        },
      },
      2,
      options.signal,
    ),
  );
}

export async function getPageBoxes(
  input: PdfInput,
  pageIndex: number,
  options?: PdfOpenOptions,
): Promise<PdfPageBoxes> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<PdfPageBoxes>(
      "getPageBoxes",
      {
        handleId: Number(doc.id),
        pageIndex,
      },
      2,
      options?.signal,
    ),
  );
}

export async function createFormFields(
  input: PdfInput,
  options: CreateFormFieldsOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    withFontLoaderRetry(options.fonts, options.fontLoader, (fonts) =>
      schedulePdfOp<Uint8Array>(
        "createFormFields",
        {
          handleId: Number(doc.id),
          options: {
            fields: options.fields,
            flatten: options.flatten,
            subsetFonts: options.subsetFonts,
            fonts,
          },
        },
        2,
        options.signal,
      ),
    ),
  );
}

export async function setPdfEncryption(
  input: PdfInput,
  options: PdfEncryptionOptions,
): Promise<Uint8Array> {
  const seed = new Uint8Array(64);
  if (globalThis.crypto?.getRandomValues) {
    globalThis.crypto.getRandomValues(seed);
  } else {
    throw new PdfError(
      "PDF1004_WASM_TRAP",
      "runtime",
      "crypto.getRandomValues is required for secure PDF encryption.",
      false,
    );
  }
  let randomSeedHex = "";
  for (let i = 0; i < seed.length; i++) {
    randomSeedHex += (seed[i] ?? 0).toString(16).padStart(2, "0");
  }
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "setEncryption",
      {
        handleId: Number(doc.id),
        options: {
          algorithm: options.algorithm,
          userPassword: options.userPassword,
          ownerPassword: options.ownerPassword,
          permissions: options.permissions,
          randomSeedHex,
        },
      },
      2,
      options.signal,
    ),
  );
}

export async function removePdfEncryption(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<Uint8Array> {
  return withTempDoc(input, options, (doc) =>
    schedulePdfOp<Uint8Array>(
      "removeEncryption",
      {
        handleId: Number(doc.id),
      },
      2,
      options?.signal,
    ),
  );
}

export async function embedPdfPages(
  targetInput: PdfInput,
  options: EmbedPdfPagesOptions,
): Promise<Uint8Array> {
  return withTempDoc(targetInput, options, (targetDoc) =>
    withTempDoc(
      options.sourcePdf,
      { password: options.sourcePassword, signal: options.signal },
      (sourceDoc) =>
        schedulePdfOp<Uint8Array>(
          "embedPdfPages",
          {
            targetHandleId: Number(targetDoc.id),
            sourceHandleId: Number(sourceDoc.id),
            options: {
              placements: options.placements,
              incremental: options.incremental,
            },
          },
          2,
          options.signal,
        ),
    ),
  );
}
