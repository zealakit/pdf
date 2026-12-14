export type PdfDomain =
  | "runtime"
  | "parse"
  | "extract"
  | "manipulate"
  | "render"
  | "ui";
export type PdfInput = Uint8Array | ArrayBuffer | Blob | File;
export type PdfPageRotation = 0 | 90 | 180 | 270;

export type PdfErrorCategory =
  | "runtime"
  | "parse"
  | "security"
  | "extract"
  | "manipulate"
  | "signature"
  | "latex"
  | "render"
  | "ui";

export type PdfErrorCode =
  | "PDF1001_EMPTY_OR_TRUNCATED"
  | "PDF1002_INPUT_TOO_LARGE"
  | "PDF1003_PAGE_LIMIT_EXCEEDED"
  | "PDF1004_WASM_TRAP"
  | "PDF1005_ABORTED"
  | "PDF1006_INVALID_TOOL_ARGS"
  | "PDF1007_DECOMPRESSION_BOMB"
  | "PDF1008_HANDLE_DISPOSED"
  | "PDF2001_PASSWORD_REQUIRED"
  | "PDF2002_INVALID_PASSWORD"
  | "PDF2003_PERMISSION_DENIED"
  | "PDF2004_CORRUPT_XREF"
  | "PDF2005_INVALID_HEADER"
  | "PDF2006_XFA_UNSUPPORTED"
  | "PDF2007_CIRCULAR_REFERENCE"
  | "PDF3001_PAGE_OUT_OF_RANGE"
  | "PDF3002_TABLE_PARSE_FAILED"
  | "PDF4001_FORM_FIELD_NOT_FOUND"
  | "PDF4002_INVALID_FIELD_VALUE"
  | "PDF4003_FONT_MISSING_GLYPH"
  | "PDF4004_GENERATE_SPEC_INVALID"
  | "PDF4005_INCREMENTAL_REDACTION_UNSUPPORTED"
  | "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED"
  | "PDF4007_DOM_UNAVAILABLE"
  | "PDF4008_ASSET_LOAD_FAILED"
  | "PDF4009_SIGNATURE_SIZE_EXCEEDED"
  | "PDF4010_SIGNATURE_INVALID"
  | "PDF4011_OCR_ALIGNMENT_INVALID"
  | "PDF4012_ARCHIVAL_VIOLATION"
  | "PDF4013_SIGNER_FAILED"
  | "PDF4014_TIMESTAMP_FAILED"
  | "PDF4015_REVOCATION_FAILED"
  | "PDF4016_CERT_CHAIN_INVALID"
  | "PDF4017_LATEX_SYNTAX_ERROR"
  | "PDF4018_LATEX_UNSUPPORTED_FEATURE"
  | "PDF4019_LATEX_COMPILE_FAILED"
  | "PDF5001_RENDER_FAILED"
  | "PDF5002_CANVAS_AREA_EXCEEDED"
  | "PDF5003_FONT_LOAD_FAILED"
  | "PDF6001_MISSING_CONTEXT"
  | "PDF6002_INVALID_AS_CHILD";

export type PdfErrorDetails = Readonly<Record<string, unknown>>;

function inferErrorCategory(
  code: PdfErrorCode,
  domain: PdfDomain,
): PdfErrorCategory {
  if (
    code === "PDF2001_PASSWORD_REQUIRED" ||
    code === "PDF2002_INVALID_PASSWORD" ||
    code === "PDF2003_PERMISSION_DENIED"
  ) {
    return "security";
  }
  if (
    code === "PDF4009_SIGNATURE_SIZE_EXCEEDED" ||
    code === "PDF4010_SIGNATURE_INVALID" ||
    code === "PDF4013_SIGNER_FAILED" ||
    code === "PDF4014_TIMESTAMP_FAILED" ||
    code === "PDF4015_REVOCATION_FAILED" ||
    code === "PDF4016_CERT_CHAIN_INVALID"
  ) {
    return "signature";
  }
  if (
    code === "PDF4017_LATEX_SYNTAX_ERROR" ||
    code === "PDF4018_LATEX_UNSUPPORTED_FEATURE" ||
    code === "PDF4019_LATEX_COMPILE_FAILED"
  ) {
    return "latex";
  }
  return domain;
}

export class PdfError extends Error {
  readonly code: PdfErrorCode;
  readonly domain: PdfDomain;
  readonly category: PdfErrorCategory;
  readonly recoverable: boolean;
  readonly details: PdfErrorDetails;

  constructor(
    code: PdfErrorCode,
    domain: PdfDomain,
    message: string,
    recoverable = false,
    details: PdfErrorDetails = {},
    category?: PdfErrorCategory,
  ) {
    super(message);
    this.name = "PdfError";
    this.code = code;
    this.domain = domain;
    this.category = category ?? inferErrorCategory(code, domain);
    this.recoverable = recoverable;
    this.details = Object.freeze({ ...details });
  }
}

export function isPdfError(value: unknown): value is PdfError {
  return value instanceof PdfError;
}

export type PdfWasmInitOptions = {
  readonly core?: WebAssembly.Module | BufferSource | URL | string | undefined;
  readonly render?:
    | WebAssembly.Module
    | BufferSource
    | URL
    | string
    | undefined;
};

export type PdfSafetyLimits = {
  readonly maxInputBytes?: number | undefined;
  readonly maxMarkupBytes?: number | undefined;
  readonly maxRecursionDepth?: number | undefined;
  readonly maxBlocks?: number | undefined;
  readonly maxExternalAssets?: number | undefined;
  readonly maxTotalAssetBytes?: number | undefined;
  readonly assetTimeoutMs?: number | undefined;
  readonly maxPageCount?: number | undefined;
  readonly maxStreamBytes?: number | undefined;
  readonly maxTotalDecompressedBytes?: number | undefined;
  readonly maxObjectDepth?: number | undefined;
};

export type PdfRuntimeConfig = {
  readonly worker?: boolean | "auto" | undefined;
  readonly maxWorkers?: number | undefined;
  readonly idleTimeoutMs?: number | undefined;
  readonly workerUrl?: URL | string | undefined;
  readonly workerFactory?: (() => Worker) | undefined;
};

export type PdfOpenOptions = {
  readonly password?: string | undefined;
  readonly allowEncryptedInspect?: boolean | undefined;
  readonly signal?: AbortSignal | undefined;
  readonly worker?: boolean | "auto" | undefined;
  readonly transferInput?: boolean | undefined;
  readonly limits?: PdfSafetyLimits | undefined;
};

export type PdfCallOptions = {
  readonly signal?: AbortSignal | undefined;
  readonly limits?: PdfSafetyLimits | undefined;
};

export type PdfEncryptionAlgorithm =
  | "none"
  | "RC4-40"
  | "RC4-128"
  | "AES-128"
  | "AES-256";
export type PdfAccessLevel = "none" | "user" | "owner";

export type PdfPermissions = {
  readonly canPrint: boolean;
  readonly canPrintHighQuality?: boolean | undefined;
  readonly canModify: boolean;
  readonly canCopy: boolean;
  readonly canAnnotate: boolean;
  readonly canFillForms: boolean;
  readonly canAssemble: boolean;
  readonly canExtractForAccessibility?: boolean | undefined;
};

export type PdfRectPt = {
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
};

export type PdfPoint = {
  readonly x: number;
  readonly y: number;
};

export type PdfMetadata = {
  readonly title: string | null;
  readonly author: string | null;
  readonly subject: string | null;
  readonly keywords: string | null;
  readonly creator: string | null;
  readonly producer: string | null;
  readonly creationDate: string | null;
  readonly modDate: string | null;
  readonly trapped?: "True" | "False" | "Unknown" | null | undefined;
  readonly language?: string | null | undefined;
};

export type PdfPageBoxes = {
  readonly mediaBox: PdfRectPt;
  readonly cropBox: PdfRectPt;
  readonly bleedBox: PdfRectPt | null;
  readonly trimBox: PdfRectPt | null;
  readonly artBox: PdfRectPt | null;
};

export type PdfPageHeuristic = {
  readonly index: number;
  readonly widthPt: number;
  readonly heightPt: number;
  readonly rotation: PdfPageRotation;
  readonly mediaBox: PdfRectPt;
  readonly cropBox: PdfRectPt;
  readonly bleedBox?: PdfRectPt | null | undefined;
  readonly trimBox?: PdfRectPt | null | undefined;
  readonly artBox?: PdfRectPt | null | undefined;
  readonly charCount: number;
  readonly imageCount: number;
  readonly vectorOpCount: number;
  readonly isLikelyScanned: boolean;
  readonly hasVisualGraphics: boolean;
};

export type PdfInspection = {
  readonly pdfVersion: string;
  readonly pageCount: number;
  readonly isEncrypted: boolean;
  readonly requiresPassword: boolean;
  readonly encryptionAlgorithm?: PdfEncryptionAlgorithm | undefined;
  readonly isAuthenticated?: boolean | undefined;
  readonly accessLevel?: PdfAccessLevel | undefined;
  readonly repaired: boolean;
  readonly permissions: PdfPermissions;
  readonly hasAcroForm: boolean;
  readonly hasXfa: boolean;
  readonly hasOutline: boolean;
  readonly hasDigitalSignatures: boolean;
  readonly existingAnnotationCount: number;
  readonly metadata: PdfMetadata;
  readonly pages: readonly PdfPageHeuristic[];
  readonly byteLength: number;
};

export type PdfOutlineNode = {
  readonly id: string;
  readonly title: string;
  readonly pageIndex: number | null;
  readonly destTopPt: number | null;
  readonly destLeftPt: number | null;
  readonly zoom: number | null;
  readonly children: readonly PdfOutlineNode[];
};

export type PdfTextSpan = {
  readonly text: string;
  readonly rectPt: PdfRectPt;
  readonly fontSizePt: number;
  readonly charOffsetStart: number;
  readonly charOffsetEnd: number;
};

export type PdfPageText = {
  readonly pageIndex: number;
  readonly text: string;
  readonly spans?: readonly PdfTextSpan[] | undefined;
};

export type ExtractTextOptions = PdfCallOptions & {
  readonly pages?: readonly number[] | undefined;
  readonly startPage?: number | undefined;
  readonly endPage?: number | undefined;
  readonly includeSpans?: boolean | undefined;
  readonly normalizeNfc?: boolean | undefined;
};

export type SearchTextOptions = PdfCallOptions & {
  readonly query: string;
  readonly pages?: readonly number[] | undefined;
  readonly caseSensitive?: boolean | undefined;
  readonly diacriticInsensitive?: boolean | undefined;
  readonly wholeWord?: boolean | undefined;
  readonly maxMatches?: number | undefined;
};

export type PdfSearchMatch = {
  readonly pageIndex: number;
  readonly matchIndex: number;
  readonly snippet: string;
  readonly rectsPt: readonly PdfRectPt[];
};

export type PdfTableCell = {
  readonly row: number;
  readonly col: number;
  readonly rowSpan: number;
  readonly colSpan: number;
  readonly text: string;
  readonly rectPt: PdfRectPt;
};

export type PdfTable = {
  readonly pageIndex: number;
  readonly bboxPt: PdfRectPt;
  readonly rowCount: number;
  readonly colCount: number;
  readonly cells: readonly PdfTableCell[];
  readonly markdown?: string | undefined;
  readonly csv?: string | undefined;
};

export type ExtractTablesOptions = PdfCallOptions & {
  readonly pages?: readonly number[] | undefined;
  readonly includeMarkdown?: boolean | undefined;
  readonly includeCsv?: boolean | undefined;
  readonly csvFormulaGuard?: boolean | undefined;
};

export type PageRangeSpec =
  | number
  | { readonly from: number; readonly to: number };

export type SplitPdfOptions = PdfCallOptions & {
  readonly preserveOutline?: boolean | undefined;
  readonly stripDangerousActions?: boolean | undefined;
};

export type MergePdfOptions = PdfCallOptions & {
  readonly formConflictPolicy?: "rename" | "preserve" | "flatten" | undefined;
  readonly bookmarkTitles?: readonly string[] | undefined;
  readonly stripDangerousActions?: boolean | undefined;
};

export type AcroFormFieldKind =
  | "text"
  | "multilineText"
  | "checkbox"
  | "radio"
  | "dropdown"
  | "listbox"
  | "signature";

export type PdfFormWidgetPlacement = {
  readonly pageIndex: number;
  readonly rectPt: PdfRectPt;
  readonly optionValue?: string | undefined;
  readonly backgroundColor?: string | undefined;
  readonly borderColor?: string | undefined;
  readonly borderWidthPt?: number | undefined;
};

export type PdfFormFieldCreateSpec = {
  readonly name: string;
  readonly kind: AcroFormFieldKind;
  readonly pageIndex?: number | undefined;
  readonly rectPt?: PdfRectPt | undefined;
  readonly widgets?: readonly PdfFormWidgetPlacement[] | undefined;
  readonly required?: boolean | undefined;
  readonly readOnly?: boolean | undefined;
  readonly defaultValue?: string | boolean | readonly string[] | undefined;
  readonly options?: readonly string[] | undefined;
  readonly maxLength?: number | undefined;
  readonly fontSizePt?: number | undefined;
};

export type CreateFormFieldsOptions = PdfCallOptions & {
  readonly fields: readonly PdfFormFieldCreateSpec[];
  readonly flatten?: boolean | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
};

export type PdfEncryptionOptions = PdfCallOptions & {
  readonly algorithm: Exclude<PdfEncryptionAlgorithm, "none">;
  readonly userPassword?: string | undefined;
  readonly ownerPassword: string;
  readonly permissions?: Partial<PdfPermissions> | undefined;
};

export type AcroFormField = {
  readonly name: string;
  readonly kind: AcroFormFieldKind;
  readonly pageIndex: number;
  readonly rectPt: PdfRectPt;
  readonly required: boolean;
  readonly readOnly: boolean;
  readonly value: string | boolean | readonly string[] | null;
  readonly options?: readonly string[] | undefined;
  readonly maxLength?: number | undefined;
};

export type FormFieldValues = Readonly<
  Record<string, string | boolean | readonly string[]>
>;
export type FontSource = Uint8Array | ArrayBuffer;
export type FontLoader = (
  fontName: string,
  textSample: string,
) => Promise<FontSource | null>;

export type FillFormOptions = PdfCallOptions & {
  readonly values: FormFieldValues;
  readonly flatten?: boolean | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
};

export type PdfAnnotationRecord =
  | {
      readonly kind: "highlight" | "underline" | "strikeout";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly rectsPt: readonly PdfRectPt[];
      readonly color: string;
      readonly opacity: number;
    }
  | {
      readonly kind: "note";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly pointPt: PdfPoint;
      readonly content: string;
      readonly author?: string | undefined;
      readonly color: string;
    }
  | {
      readonly kind: "freeText";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly rectPt: PdfRectPt;
      readonly text: string;
      readonly fontSizePt: number;
      readonly color: string;
    }
  | {
      readonly kind: "ink";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly strokes: readonly (readonly PdfPoint[])[];
      readonly strokeWidthPt: number;
      readonly color: string;
      readonly opacity: number;
    }
  | {
      readonly kind: "rect" | "ellipse" | "arrow" | "line";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly startPt: PdfPoint;
      readonly endPt: PdfPoint;
      readonly strokeWidthPt: number;
      readonly strokeColor: string;
      readonly fillColor?: string | undefined;
      readonly opacity: number;
    }
  | {
      readonly kind: "stamp";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly rectPt: PdfRectPt;
      readonly label: string;
      readonly color: string;
    }
  | {
      readonly kind: "image" | "signature";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly rectPt: PdfRectPt;
      readonly imageBytes?: Uint8Array | undefined;
      readonly strokes?: readonly (readonly PdfPoint[])[];
      readonly signerName?: string | undefined;
      readonly signedAtIso?: string | undefined;
    }
  | {
      readonly kind: "measureDistance" | "measureArea";
      readonly id: string;
      readonly pageUid: string;
      readonly pageIndex: number;
      readonly pointsPt: readonly PdfPoint[];
      readonly labelText: string;
      readonly color: string;
    };

export type DigestSigner = (digestSha256: Uint8Array) => Promise<Uint8Array>;

export type PdfSaveMode = "auto" | "rewrite" | "incremental";

export type PdfPageImageInfo = {
  readonly imageId: string;
  readonly pageIndex: number;
  readonly name: string;
  readonly rectPt: PdfRectPt;
  readonly widthPx: number;
  readonly heightPx: number;
  readonly colorSpace: string;
  readonly bitsPerComponent: number;
};

export type PdfImageReplacement = {
  readonly pageIndex: number;
  readonly targetImageId?: string | undefined;
  readonly rectPt?: PdfRectPt | undefined;
  readonly imageBytes: Uint8Array;
  readonly mimeType?: "image/png" | "image/jpeg" | "image/webp" | undefined;
};

export type PdfRedactionSpec = {
  readonly pageIndex: number;
  readonly rectsPt: readonly PdfRectPt[];
  readonly fillColor?: string | undefined;
  readonly overlayText?: string | undefined;
};

export type PdfContentPatch = {
  readonly pageIndex: number;
  readonly rectPt: PdfRectPt;
  readonly backgroundColor?: string | undefined;
  readonly replacementText?: string | undefined;
  readonly fontSizePt?: number | undefined;
  readonly color?: string | undefined;
};

export type ApplyEditsOptions = PdfCallOptions & {
  readonly annotations?: readonly PdfAnnotationRecord[] | undefined;
  readonly deleteAnnotationIds?: readonly string[] | undefined;
  readonly createFormFields?: readonly PdfFormFieldCreateSpec[] | undefined;
  readonly imageReplacements?: readonly PdfImageReplacement[] | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
  readonly redactions?: readonly PdfRedactionSpec[] | undefined;
  readonly contentPatches?: readonly PdfContentPatch[] | undefined;
  readonly formValues?: FormFieldValues | undefined;
  readonly pageOrder?: readonly number[] | undefined;
  readonly pageRotations?:
    | Readonly<Record<number, PdfPageRotation>>
    | undefined;
  readonly saveMode?: PdfSaveMode | undefined;
  readonly flatten?: boolean | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly stripDangerousActions?: boolean | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
  readonly signDigest?: DigestSigner | undefined;
};

export type PdfWindingRule = "nonzero" | "evenodd";
export type PdfBlendMode =
  | "Normal"
  | "Multiply"
  | "Screen"
  | "Overlay"
  | "Darken"
  | "Lighten"
  | "ColorDodge"
  | "ColorBurn"
  | "HardLight"
  | "SoftLight"
  | "Difference"
  | "Exclusion";

export type PdfExtGStateSpec = {
  readonly id: string;
  readonly fillOpacity?: number | undefined;
  readonly strokeOpacity?: number | undefined;
  readonly blendMode?: PdfBlendMode | undefined;
};

export type PdfGradientStop = {
  readonly offset: number;
  readonly color: string;
};

export type PdfShadingSpec =
  | {
      readonly id: string;
      readonly kind: "axial";
      readonly x0: number;
      readonly y0: number;
      readonly x1: number;
      readonly y1: number;
      readonly stops: readonly PdfGradientStop[];
    }
  | {
      readonly id: string;
      readonly kind: "radial";
      readonly x0: number;
      readonly y0: number;
      readonly r0: number;
      readonly x1: number;
      readonly y1: number;
      readonly r1: number;
      readonly stops: readonly PdfGradientStop[];
    };

export type PdfVectorDrawOp = {
  readonly pathData: string;
  readonly windingRule?: PdfWindingRule | undefined;
  readonly flipY?: boolean | undefined;
  readonly scale?: number | undefined;
  readonly xPt?: number | undefined;
  readonly yPt?: number | undefined;
  readonly fillColor?: string | undefined;
  readonly fillShadingId?: string | undefined;
  readonly fillPatternId?: string | undefined;
  readonly strokeColor?: string | undefined;
  readonly strokeWidthPt?: number | undefined;
  readonly extGStateId?: string | undefined;
};

export type PdfPatternSpec =
  | {
      readonly id: string;
      readonly kind: "tiling";
      readonly widthPt: number;
      readonly heightPt: number;
      readonly xStepPt?: number | undefined;
      readonly yStepPt?: number | undefined;
      readonly ops: readonly PdfVectorDrawOp[];
    }
  | {
      readonly id: string;
      readonly kind: "image";
      readonly widthPt: number;
      readonly heightPt: number;
      readonly imageBytes: Uint8Array;
    };

export type PdfFormXObjectSpec = {
  readonly id: string;
  readonly bboxPt: PdfRectPt;
  readonly ops: readonly PdfVectorDrawOp[];
};

export type PdfPathBuilder = {
  readonly moveTo: (x: number, y: number) => PdfPathBuilder;
  readonly lineTo: (x: number, y: number) => PdfPathBuilder;
  readonly cubicCurveTo: (
    cx1: number,
    cy1: number,
    cx2: number,
    cy2: number,
    x: number,
    y: number,
  ) => PdfPathBuilder;
  readonly quadraticCurveTo: (
    cx: number,
    cy: number,
    x: number,
    y: number,
  ) => PdfPathBuilder;
  readonly closePath: () => PdfPathBuilder;
  readonly svgPath: (d: string) => PdfPathBuilder;
  readonly toSvgPathData: () => string;
  readonly fill: (options?: {
    readonly color?: string | undefined;
    readonly windingRule?: PdfWindingRule | undefined;
    readonly extGStateId?: string | undefined;
  }) => PdfVectorDrawOp;
  readonly stroke: (options?: {
    readonly color?: string | undefined;
    readonly strokeWidthPt?: number | undefined;
    readonly extGStateId?: string | undefined;
  }) => PdfVectorDrawOp;
};

export type PdfEmbeddedPagePlacement = {
  readonly sourcePageIndex: number;
  readonly targetPageIndex: number;
  readonly xPt?: number | undefined;
  readonly yPt?: number | undefined;
  readonly scale?: number | undefined;
  readonly rotation?: PdfPageRotation | undefined;
  readonly opacity?: number | undefined;
  readonly layer?: "background" | "foreground" | undefined;
};

export type EmbedPdfPagesOptions = PdfCallOptions & {
  readonly sourcePdf: PdfInput;
  readonly sourcePassword?: string | undefined;
  readonly placements: readonly PdfEmbeddedPagePlacement[];
  readonly incremental?: boolean | undefined;
};

export type SetMetadataOptions = Partial<PdfMetadata> &
  PdfOpenOptions & {
    readonly incremental?: boolean | undefined;
  };

export type PdfTextMetrics = {
  readonly widthPt: number;
  readonly heightPt: number;
  readonly ascentPt: number;
  readonly descentPt: number;
};

export type MeasureTextOptions = {
  readonly fontName?: string | undefined;
  readonly fontBytes?: FontSource | undefined;
  readonly fontSizePt: number;
  readonly bold?: boolean | undefined;
  readonly italic?: boolean | undefined;
};

export type PdfTextAlign = "left" | "center" | "right" | "justify";

export type PdfTextRun = {
  readonly text: string;
  readonly bold?: boolean | undefined;
  readonly italic?: boolean | undefined;
  readonly underline?: boolean | undefined;
  readonly strikeout?: boolean | undefined;
  readonly code?: boolean | undefined;
  readonly fontSizePt?: number | undefined;
  readonly color?: string | undefined;
  readonly backgroundColor?: string | undefined;
  readonly fontName?: string | undefined;
  readonly linkUrl?: string | undefined;
};

export type PdfPaginationPolicy = {
  readonly keepTogether?: boolean | undefined;
  readonly keepWithNext?: boolean | undefined;
  readonly breakBefore?: "auto" | "page" | undefined;
  readonly breakAfter?: "auto" | "page" | undefined;
  readonly orphans?: number | undefined;
  readonly widows?: number | undefined;
};

export type PdfTableColumnSpec = {
  readonly key?: string | undefined;
  readonly header: string;
  readonly widthPt?: number | undefined;
  readonly minWidthPt?: number | undefined;
  readonly weight?: number | undefined;
  readonly align?: PdfTextAlign | undefined;
  readonly pinned?: boolean | undefined;
};

export type PdfTableCellSpec = {
  readonly text?: string | undefined;
  readonly runs?: readonly PdfTextRun[] | undefined;
  readonly colSpan?: number | undefined;
  readonly rowSpan?: number | undefined;
  readonly align?: PdfTextAlign | undefined;
  readonly backgroundColor?: string | undefined;
};

export type WideTableStrategy = "scale-to-fit" | "split-columns";

export type PdfBlockSpec =
  | {
      readonly kind: "heading";
      readonly level: 1 | 2 | 3 | 4;
      readonly text: string;
      readonly runs?: readonly PdfTextRun[] | undefined;
      readonly align?: PdfTextAlign | undefined;
      readonly keepWithNext?: boolean | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "paragraph";
      readonly text: string;
      readonly runs?: readonly PdfTextRun[] | undefined;
      readonly fontSizePt?: number | undefined;
      readonly align?: PdfTextAlign | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "blockquote";
      readonly text?: string | undefined;
      readonly runs?: readonly PdfTextRun[] | undefined;
      readonly borderColor?: string | undefined;
      readonly backgroundColor?: string | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "codeBlock";
      readonly code: string;
      readonly language?: string | undefined;
      readonly backgroundColor?: string | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "list";
      readonly ordered: boolean;
      readonly start?: number | undefined;
      readonly items: readonly {
        readonly text?: string | undefined;
        readonly runs?: readonly PdfTextRun[] | undefined;
        readonly indentLevel?: number | undefined;
      }[];
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "horizontalRule";
      readonly color?: string | undefined;
      readonly thicknessPt?: number | undefined;
    }
  | {
      readonly kind: "box";
      readonly paddingPt?: number | undefined;
      readonly borderWidthPt?: number | undefined;
      readonly borderColor?: string | undefined;
      readonly borderRadiusPt?: number | undefined;
      readonly backgroundColor?: string | undefined;
      readonly children: readonly PdfBlockSpec[];
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "keyValue";
      readonly items: readonly {
        readonly label: string;
        readonly value: string;
      }[];
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "table";
      readonly headers: readonly string[];
      readonly rows: readonly (readonly string[])[];
      readonly columns?: readonly PdfTableColumnSpec[] | undefined;
      readonly richRows?:
        | readonly (readonly (string | PdfTableCellSpec)[])[]
        | undefined;
      readonly repeatHeader?: boolean | undefined;
      readonly wideTableStrategy?: WideTableStrategy | undefined;
      readonly pinnedColumnCount?: number | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "image";
      readonly bytes: Uint8Array;
      readonly widthPt: number;
      readonly heightPt?: number | undefined;
      readonly altText?: string | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | {
      readonly kind: "vector";
      readonly widthPt: number;
      readonly heightPt: number;
      readonly ops?: readonly PdfVectorDrawOp[] | undefined;
      readonly formXObjectId?: string | undefined;
      readonly pagination?: PdfPaginationPolicy | undefined;
    }
  | { readonly kind: "pageBreak" };

export type GeneratePdfSpec = {
  readonly title?: string | undefined;
  readonly metadata?: Partial<PdfMetadata> | undefined;
  readonly pageSize?:
    | "A4"
    | "Letter"
    | { readonly widthPt: number; readonly heightPt: number }
    | undefined;
  readonly orientation?: "portrait" | "landscape" | undefined;
  readonly marginsPt?:
    | {
        readonly top: number;
        readonly right: number;
        readonly bottom: number;
        readonly left: number;
      }
    | undefined;
  readonly headerText?: string | undefined;
  readonly footerText?: string | undefined;
  readonly pagination?: PdfPaginationPolicy | undefined;
  readonly blocks: readonly PdfBlockSpec[];
  readonly extGStates?: readonly PdfExtGStateSpec[] | undefined;
  readonly shadings?: readonly PdfShadingSpec[] | undefined;
  readonly patterns?: readonly PdfPatternSpec[] | undefined;
  readonly formXObjects?: readonly PdfFormXObjectSpec[] | undefined;
  readonly subsetFonts?: boolean | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
};

export type PdfRichDocumentAdapter<TSource> = {
  readonly toGenerateSpec: (
    source: TSource,
  ) => GeneratePdfSpec | Promise<GeneratePdfSpec>;
};

export type PdfTableStreamAdapter<
  TSource,
  TRow = Readonly<Record<string, unknown>>,
> = {
  readonly getTitle?: ((source: TSource) => string | undefined) | undefined;
  readonly getColumns: (
    source: TSource,
  ) => readonly PdfTableColumnSpec[] | Promise<readonly PdfTableColumnSpec[]>;
  readonly getRows: (
    source: TSource,
    options?: { readonly signal?: AbortSignal | undefined },
  ) => AsyncIterable<TRow> | Iterable<TRow>;
  readonly formatCell?:
    | ((
        row: TRow,
        column: PdfTableColumnSpec,
        rowIndex: number,
      ) => string | PdfTableCellSpec)
    | undefined;
};

export type ExportTableOptions = PdfCallOptions & {
  readonly title?: string | undefined;
  readonly pageSize?: GeneratePdfSpec["pageSize"] | undefined;
  readonly orientation?: GeneratePdfSpec["orientation"] | undefined;
  readonly marginsPt?: GeneratePdfSpec["marginsPt"] | undefined;
  readonly headerText?: string | undefined;
  readonly footerText?: string | undefined;
  readonly repeatHeader?: boolean | undefined;
  readonly wideTableStrategy?: WideTableStrategy | undefined;
  readonly pinnedColumnCount?: number | undefined;
  readonly chunkSize?: number | undefined;
  readonly maxRows?: number | undefined;
  readonly fonts?: Readonly<Record<string, FontSource>> | undefined;
  readonly fontLoader?: FontLoader | undefined;
};

export type OptimizePdfPreset = "web" | "archive" | "min-size" | "lossless";

export type OptimizePdfOptions = PdfCallOptions & {
  readonly preset?: OptimizePdfPreset | undefined;
  readonly targetDpi?: number | undefined;
  readonly jpegQuality?: number | undefined;
  readonly deduplicateStreams?: boolean | undefined;
  readonly pruneUnusedObjects?: boolean | undefined;
  readonly useObjectStreams?: boolean | undefined;
  readonly stripMetadata?: boolean | undefined;
  readonly allowInvalidateSignatures?: boolean | undefined;
};

export type OptimizePdfResult = {
  readonly pdfBytes: Uint8Array;
  readonly originalByteLength: number;
  readonly optimizedByteLength: number;
  readonly savingsRatio: number;
  readonly deduplicatedStreams: number;
  readonly downsampledImages: number;
  readonly prunedObjects: number;
};

export type PdfOcrWordBox = {
  readonly text: string;
  readonly rectPt: PdfRectPt;
  readonly confidence?: number | undefined;
};

export type PdfOcrPageOverlay = {
  readonly pageIndex: number;
  readonly words: readonly PdfOcrWordBox[];
  readonly sourceImageWidthPx?: number | undefined;
  readonly sourceImageHeightPx?: number | undefined;
};

export type EmbedOcrOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly pages: readonly PdfOcrPageOverlay[];
  readonly overwriteExisting?: boolean | undefined;
  readonly preserveSignatures?: boolean | undefined;
  readonly fontFamily?: string | undefined;
};

export type PdfLayerInfo = {
  readonly id: string;
  readonly name: string;
  readonly visible: boolean;
  readonly intent: string;
  readonly pageIndices: readonly number[];
  readonly locked: boolean;
};

export type PdfArchivalProfile = "PDF/A-2b";

export type PdfArchivalViolation = {
  readonly code: string;
  readonly severity: "error" | "warning";
  readonly message: string;
  readonly pageIndex?: number | null | undefined;
  readonly objectRef?: string | null | undefined;
  readonly autoFixable: boolean;
};

export type PdfArchivalReport = {
  readonly profile: PdfArchivalProfile;
  readonly compliant: boolean;
  readonly violations: readonly PdfArchivalViolation[];
};

export type ConvertPdfAOptions = PdfCallOptions & {
  readonly password?: string | undefined;
  readonly profile?: PdfArchivalProfile | undefined;
  readonly srgbProfile?: boolean | undefined;
  readonly stripDisallowedActions?: boolean | undefined;
};

export type PdfDocumentHandle = {
  readonly id: string;
  readonly pageCount: number;
  inspect(options?: PdfCallOptions): Promise<PdfInspection>;
  authenticate?(
    password: string,
    options?: PdfCallOptions,
  ): Promise<PdfInspection>;
  reloadFromBytes?(
    bytes: PdfInput,
    options?: PdfOpenOptions,
  ): Promise<PdfInspection>;
  extractOutline(options?: PdfCallOptions): Promise<readonly PdfOutlineNode[]>;
  extractText(options?: ExtractTextOptions): Promise<readonly PdfPageText[]>;
  search(options: SearchTextOptions): Promise<readonly PdfSearchMatch[]>;
  extractTables(options?: ExtractTablesOptions): Promise<readonly PdfTable[]>;
  getMetadata?(options?: PdfCallOptions): Promise<PdfMetadata>;
  setMetadata?(
    metadata: Partial<PdfMetadata>,
    options?: PdfCallOptions,
  ): Promise<Uint8Array>;
  getPageBoxes?(
    pageIndex: number,
    options?: PdfCallOptions,
  ): Promise<PdfPageBoxes>;
  getFormFields(options?: PdfCallOptions): Promise<readonly AcroFormField[]>;
  createFormFields?(options: CreateFormFieldsOptions): Promise<Uint8Array>;
  getAnnotations(
    options?: PdfCallOptions & {
      readonly pages?: readonly number[] | undefined;
    },
  ): Promise<readonly PdfAnnotationRecord[]>;
  getPageImages(
    options?: PdfCallOptions & {
      readonly pages?: readonly number[] | undefined;
    },
  ): Promise<readonly PdfPageImageInfo[]>;
  getLayers(options?: PdfCallOptions): Promise<readonly PdfLayerInfo[]>;
  embedOcrTextLayer(options: EmbedOcrOptions): Promise<Uint8Array>;
  validateArchival(
    options?: PdfCallOptions & {
      readonly profile?: PdfArchivalProfile | undefined;
    },
  ): Promise<PdfArchivalReport>;
  convertToPdfA(options?: ConvertPdfAOptions): Promise<{
    readonly pdfBytes: Uint8Array;
    readonly report: PdfArchivalReport;
  }>;
  fillForm(options: FillFormOptions): Promise<Uint8Array>;
  applyEditsAndExport(options: ApplyEditsOptions): Promise<Uint8Array>;
  embedPdfPages?(options: EmbedPdfPagesOptions): Promise<Uint8Array>;
  setEncryption?(options: PdfEncryptionOptions): Promise<Uint8Array>;
  removeEncryption?(options?: PdfCallOptions): Promise<Uint8Array>;
  optimizePdf(options?: OptimizePdfOptions): Promise<OptimizePdfResult>;
  dispose(): Promise<void>;
  [Symbol.asyncDispose](): Promise<void>;
};

export type PdfExportImageMode =
  | "extract"
  | "placeholder"
  | "data-url"
  | "none";

export type PdfExportWarningCode =
  | "asset-limit-reached"
  | "scanned-page-no-text"
  | "unsafe-link-stripped"
  | "font-style-inferred"
  | "oversized-table-fallback";

export type PdfExportWarning = {
  readonly code: PdfExportWarningCode;
  readonly pageIndex: number;
  readonly message: string;
};

export type PdfExportAsset = {
  readonly assetId: string;
  readonly pageIndex: number;
  readonly fileName: string;
  readonly mimeType: "image/png" | "image/jpeg" | "image/webp";
  readonly widthPx: number;
  readonly heightPx: number;
  readonly bytes: Uint8Array;
};
