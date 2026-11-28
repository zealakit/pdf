import {
  PdfError,
  type PdfCallOptions,
  type PdfDocumentHandle,
  type PdfInput,
  type PdfOpenOptions,
  type PdfRectPt,
} from "../types.js";

export type RenderOutputFormat = "raw-rgba" | "webp" | "png" | "jpeg";
export type RenderPageOptions = PdfCallOptions & {
  readonly scale?: number | undefined;
  readonly dpi?: number | undefined;
  readonly maxDimension?: number | undefined;
  readonly format?: RenderOutputFormat | undefined;
  readonly quality?: number | undefined;
  readonly background?: string | "transparent" | undefined;
  readonly renderAnnotations?: boolean | undefined;
  readonly clipRectPt?: PdfRectPt | undefined;
  readonly priority?: "immediate" | "overscan" | "background" | undefined;
};

export type RenderedPageEncoded = {
  readonly format: "webp" | "png" | "jpeg";
  readonly pageIndex: number;
  readonly widthPx: number;
  readonly heightPx: number;
  readonly data: Uint8Array;
  readonly mimeType: string;
};

export type RenderedPageRgba = {
  readonly format: "raw-rgba";
  readonly pageIndex: number;
  readonly widthPx: number;
  readonly heightPx: number;
  readonly rgba: Uint8ClampedArray;
};

export type RenderPageResult = RenderedPageRgba | RenderedPageEncoded;

export async function renderPage(
  _handleOrInput: PdfDocumentHandle | PdfInput,
  pageIndex: number,
  _options?: RenderPageOptions & PdfOpenOptions,
): Promise<RenderPageResult> {
  throw new PdfError(
    "PDF5001_RENDER_FAILED",
    "render",
    `Renderer module is not initialized for page ${pageIndex}.`,
    true,
    { pageIndex },
  );
}
