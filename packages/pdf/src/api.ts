import {
  PdfError,
  type AcroFormField,
  type ApplyEditsOptions,
  type ConvertPdfAOptions,
  type EmbedOcrOptions,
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
  type PdfInput,
  type PdfInspection,
  type PdfLayerInfo,
  type PdfOpenOptions,
  type PdfOutlineNode,
  type PdfPageImageInfo,
  type PdfPageRotation,
  type PdfPageText,
  type PdfSearchMatch,
  type PdfTable,
  type PdfWasmInitOptions,
  type SearchTextOptions,
  type SplitPdfOptions,
} from "./types.js";
import { normalizePdfInput, setCoreWasmSource } from "./wasm-bridge.js";
import {
  assertHandleActive,
  markHandleDisposed,
  markHandlePinned,
  schedulePdfOp,
  setHandleBytes,
} from "./worker-scheduler.js";

export { configurePdfRuntime, disposePdfWorkers } from "./worker-scheduler.js";

export async function initPdfWasm(options?: PdfWasmInitOptions): Promise<void> {
  setCoreWasmSource(options);
  await schedulePdfOp("init", { options }, 0);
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

function createDocumentHandle(
  handleId: number,
  pageCount: number,
): PdfDocumentHandle {
  let disposed = false;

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

  return {
    id: String(handleId),
    pageCount,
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
              stripDangerousActions: options.stripDangerousActions,
              fonts,
            },
          },
          2,
          options.signal,
        ),
      );
    },
    async dispose(): Promise<void> {
      if (disposed) {
        return;
      }
      disposed = true;
      markHandleDisposed(handleId);
      await schedulePdfOp("close", { handleId }, 2).catch(() => undefined);
    },
    async [Symbol.asyncDispose](): Promise<void> {
      await this.dispose();
    },
  };
}

export async function openPdf(
  input: PdfInput,
  options?: PdfOpenOptions,
): Promise<PdfDocumentHandle> {
  const bytes = await normalizePdfInput(input);
  const opened = await schedulePdfOp<{
    readonly handleId: number;
    readonly pageCount: number;
  }>(
    "open",
    {
      bytes,
      options: {
        password: options?.password,
        limits: options?.limits,
      },
    },
    2,
    options?.signal,
  );
  markHandlePinned(opened.handleId, 0);
  setHandleBytes(opened.handleId, bytes);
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
  return withTempDoc(input, options, async (doc) => {
    const afterPageIndex = indices.length > 0 ? indices[0] : 0;
    return schedulePdfOp<Uint8Array>(
      "insertBlank",
      {
        handleId: Number(doc.id),
        options: {
          afterPageIndex,
          count: indices.length.valueOf() || 1,
        },
      },
      2,
      options?.signal,
    );
  });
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

export async function generatePdf(
  spec: GeneratePdfSpec,
  options?: PdfCallOptions,
): Promise<Uint8Array> {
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
    schedulePdfOp<Uint8Array>(
      "generate",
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
          fonts,
        },
      },
      2,
      options?.signal,
    ),
  );
}
