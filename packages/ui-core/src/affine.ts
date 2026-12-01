import type { PdfRectPt } from "@zealakit/pdf";

export type PdfCssRect = {
  readonly left: number;
  readonly top: number;
  readonly width: number;
  readonly height: number;
};

export type PdfPointPt = {
  readonly x: number;
  readonly y: number;
};

/**
 * Converts a PDF user-space rectangle (origin bottom-left, points) into CSS
 * pixel coordinates (origin top-left) honoring scale and page rotation.
 */
export function pdfRectPtToCssRect(
  rect: PdfRectPt,
  pageHeightPt: number,
  scale = 1,
  rotation: 0 | 90 | 180 | 270 = 0,
  pageWidthPt = 612,
): PdfCssRect {
  const s = Number.isFinite(scale) && scale > 0 ? scale : 1;
  switch (rotation) {
    case 90:
      return {
        left: rect.y * s,
        top: rect.x * s,
        width: rect.height * s,
        height: rect.width * s,
      };
    case 180:
      return {
        left: (pageWidthPt - (rect.x + rect.width)) * s,
        top: rect.y * s,
        width: rect.width * s,
        height: rect.height * s,
      };
    case 270:
      return {
        left: (pageHeightPt - (rect.y + rect.height)) * s,
        top: (pageWidthPt - (rect.x + rect.width)) * s,
        width: rect.height * s,
        height: rect.width * s,
      };
    default:
      return {
        left: rect.x * s,
        top: (pageHeightPt - (rect.y + rect.height)) * s,
        width: rect.width * s,
        height: rect.height * s,
      };
  }
}

/**
 * Converts a CSS pixel point (origin top-left) back into PDF user-space
 * coordinates (origin bottom-left, points).
 */
export function cssPointToPdfPoint(
  xPx: number,
  yPx: number,
  pageHeightPt: number,
  scale = 1,
  rotation: 0 | 90 | 180 | 270 = 0,
  pageWidthPt = 612,
): PdfPointPt {
  const s = Number.isFinite(scale) && scale > 0 ? scale : 1;
  const xPt = xPx / s;
  const yPt = yPx / s;
  switch (rotation) {
    case 90:
      return { x: yPt, y: xPt };
    case 180:
      return { x: pageWidthPt - xPt, y: yPt };
    case 270:
      return { x: pageWidthPt - yPt, y: pageHeightPt - xPt };
    default:
      return { x: xPt, y: pageHeightPt - yPt };
  }
}
