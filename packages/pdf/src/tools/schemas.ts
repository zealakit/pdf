export type JsonSchema = Readonly<Record<string, unknown>>;

export type PdfToolDefinition = {
  readonly name: string;
  readonly description: string;
  readonly inputSchema: JsonSchema;
};

export const PDF_TOOL_DEFINITIONS: readonly PdfToolDefinition[] = [
  {
    name: "pdf_inspect",
    description:
      "Inspect PDF metadata, page dimensions, encryption/permissions, form presence, and scanned-page heuristics.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_extract_outline",
    description: "Extract hierarchical table-of-contents bookmarks from a PDF.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_extract_text",
    description:
      "Extract reading-order text from bounded PDF page ranges with automatic token truncation.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          maxItems: 10,
        },
        startPage: { type: "integer", minimum: 0 },
        endPage: { type: "integer", minimum: 0 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_extract_tables",
    description:
      "Extract structured tables from PDF pages as JSON, Markdown, or formula-safe CSV.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          maxItems: 10,
        },
        format: { type: "string", enum: ["json", "markdown", "csv"] },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_search",
    description:
      "Search PDF pages with optional case and Vietnamese diacritic insensitivity.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef", "query"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        query: { type: "string", minLength: 1 },
        pages: { type: "array", items: { type: "integer", minimum: 0 } },
        caseSensitive: { type: "boolean" },
        diacriticInsensitive: { type: "boolean" },
        maxMatches: { type: "integer", minimum: 1, maximum: 200 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_render_pages",
    description:
      "Render 1 to 5 PDF pages to WebP, JPEG, or PNG images for multimodal inspection.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef", "pages"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          minItems: 1,
          maxItems: 5,
        },
        maxDimension: { type: "integer", minimum: 256, maximum: 2048 },
        format: { type: "string", enum: ["webp", "jpeg", "png"] },
        includeBase64: { type: "boolean" },
        hiddenLayerIds: { type: "array", items: { type: "string" } },
        visibleLayerIds: { type: "array", items: { type: "string" } },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_split",
    description:
      "Split selected pages or ranges into a clean garbage-collected PDF.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef", "ranges"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        ranges: {
          type: "array",
          minItems: 1,
          items: {
            anyOf: [
              { type: "integer", minimum: 0 },
              {
                type: "object",
                additionalProperties: false,
                required: ["from", "to"],
                properties: {
                  from: { type: "integer", minimum: 0 },
                  to: { type: "integer", minimum: 0 },
                },
              },
            ],
          },
        },
        preserveOutline: { type: "boolean" },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_merge",
    description:
      "Merge 2 to 32 PDFs in order with AcroForm conflict resolution.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRefs"],
      properties: {
        fileRefs: {
          type: "array",
          items: { type: "string", minLength: 1 },
          minItems: 2,
          maxItems: 32,
        },
        formConflictPolicy: {
          type: "string",
          enum: ["rename", "preserve", "flatten"],
        },
      },
    },
  },
  {
    name: "pdf_get_form_fields",
    description:
      "List AcroForm fields, kinds, coordinates, options, and current values.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_fill_form",
    description: "Fill AcroForm fields and regenerate appearance streams.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef", "values"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        values: { type: "object", additionalProperties: true },
        flatten: { type: "boolean" },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_apply_edits",
    description:
      "Apply annotations, deletions, metadata updates, form values, content patches, or redactions to a PDF with signature-safe incremental or full rewrite save.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
        annotations: { type: "array", maxItems: 500 },
        deleteAnnotationIds: {
          type: "array",
          items: { type: "string" },
          maxItems: 500,
        },
        imageReplacements: { type: "array", maxItems: 100 },
        formValues: { type: "object", additionalProperties: true },
        metadata: { type: "object", additionalProperties: true },
        redactions: { type: "array", maxItems: 500 },
        contentPatches: { type: "array", maxItems: 500 },
        saveMode: { type: "string", enum: ["auto", "rewrite", "incremental"] },
        flatten: { type: "boolean" },
      },
    },
  },
  {
    name: "pdf_convert_html",
    description:
      "Convert styled HTML+CSS strings into a selectable vector PDF with Smart Pagination.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["html"],
      properties: {
        html: { type: "string", minLength: 1, maxLength: 2_097_152 },
        pageSize: {
          anyOf: [
            { type: "string", enum: ["A4", "Letter"] },
            {
              type: "object",
              additionalProperties: false,
              required: ["widthPt", "heightPt"],
              properties: {
                widthPt: { type: "number", minimum: 72 },
                heightPt: { type: "number", minimum: 72 },
              },
            },
          ],
        },
        orientation: { type: "string", enum: ["portrait", "landscape"] },
        marginsPt: { type: "object", additionalProperties: true },
        headerText: { type: "string" },
        footerText: { type: "string" },
        baseCss: { type: "string" },
        imageRefs: {
          type: "object",
          additionalProperties: { type: "string", minLength: 1 },
        },
        archivalProfile: { type: "string", enum: ["PDF/A-2b"] },
      },
    },
  },
  {
    name: "pdf_generate",
    description:
      "Generate a clean paginated PDF report from structured blocks.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["spec"],
      properties: {
        spec: { type: "object", additionalProperties: true },
      },
    },
  },
  {
    name: "pdf_diff",
    description:
      "Compare two PDF revisions with shingle page-shift alignment, reading-order spans, numeric deltas, and form/metadata diffs.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["baseFileRef", "revisedFileRef"],
      properties: {
        baseFileRef: { type: "string", minLength: 1 },
        revisedFileRef: { type: "string", minLength: 1 },
        alignPages: { type: "boolean" },
        detectNumericChanges: { type: "boolean" },
        maxChanges: { type: "integer", minimum: 1, maximum: 500 },
      },
    },
  },
  {
    name: "pdf_optimize",
    description:
      "Compact PDF size via CTM-aware DPI downsampling, SHA-256 stream deduplication, unused object pruning, and /ObjStm packing.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        preset: {
          type: "string",
          enum: ["web", "archive", "min-size", "lossless"],
        },
        targetDpi: { type: "number", minimum: 36, maximum: 600 },
        allowInvalidateSignatures: { type: "boolean" },
      },
    },
  },
  {
    name: "pdf_verify_signatures",
    description:
      "Verify cryptographic PAdES-B-B / PAdES-B-T digital signatures, ByteRange integrity, and signer certificates.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_embed_ocr",
    description:
      "Embed an invisible searchable OCR text layer (3 Tr) onto scanned PDF pages using calibrated word bounding boxes.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef", "pages"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: { type: "array", minLength: 1, maxItems: 50 },
        overwriteExisting: { type: "boolean" },
        skipPagesWithExistingText: { type: "boolean" },
      },
    },
  },
  {
    name: "pdf_validate_archival",
    description:
      "Validate PDF/A-2b archival compliance and optionally convert/normalize into a compliant PDF/A-2b document.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        profile: { type: "string", enum: ["PDF/A-2b"] },
        convert: { type: "boolean" },
      },
    },
  },
  {
    name: "pdf_to_markdown",
    description:
      "Convert bounded PDF page ranges into clean GitHub-Flavored Markdown (headings, de-hyphenated prose, exact-once pipe tables, lists, links, optional boilerplate stripping).",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          maxItems: 10,
        },
        startPage: { type: "integer", minimum: 0 },
        endPage: { type: "integer", minimum: 0 },
        stripHeadersFooters: { type: "boolean" },
        includeFrontmatter: { type: "boolean" },
        includePageMarkers: { type: "boolean" },
        extractImages: { type: "boolean" },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_to_html",
    description:
      "Convert bounded PDF page ranges into XSS-sanitized semantic HTML5 or layout-preserving positioned HTML.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          maxItems: 10,
        },
        startPage: { type: "integer", minimum: 0 },
        endPage: { type: "integer", minimum: 0 },
        mode: { type: "string", enum: ["semantic", "layout"] },
        standalone: { type: "boolean" },
        stripHeadersFooters: { type: "boolean" },
        extractImages: { type: "boolean" },
        storeAsArtifact: { type: "boolean" },
        password: { type: "string" },
      },
    },
  },
  {
    name: "pdf_to_latex",
    description:
      "Best-effort structural reflow converting bounded PDF page ranges into LaTeX source (sections, lists, tabular/booktabs tables, verbatim blocks, optional preamble, and bounded image assets).",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        pages: {
          type: "array",
          items: { type: "integer", minimum: 0 },
          maxItems: 10,
        },
        startPage: { type: "integer", minimum: 0 },
        endPage: { type: "integer", minimum: 0 },
        includePreamble: { type: "boolean" },
        documentClass: { type: "string", enum: ["article", "report", "book"] },
        tableStyle: { type: "string", enum: ["tabular", "booktabs"] },
        stripHeadersFooters: { type: "boolean" },
        extractImages: { type: "boolean" },
        storeAsArtifact: { type: "boolean" },
        password: { type: "string" },
      },
    },
  },
  {
    name: "latex_to_pdf",
    description:
      "Compile a sandboxed structural LaTeX source string (with optional preloaded imageRefs and UTF-8/Vietnamese support) into a selectable vector PDF.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["latex"],
      properties: {
        latex: { type: "string", minLength: 1, maxLength: 2_097_152 },
        title: { type: "string" },
        documentClass: { type: "string", enum: ["article", "report", "book"] },
        pageSize: {
          anyOf: [
            { type: "string", enum: ["A4", "Letter"] },
            {
              type: "object",
              additionalProperties: false,
              required: ["widthPt", "heightPt"],
              properties: {
                widthPt: { type: "number", minimum: 72 },
                heightPt: { type: "number", minimum: 72 },
              },
            },
          ],
        },
        orientation: { type: "string", enum: ["portrait", "landscape"] },
        marginsPt: { type: "object", additionalProperties: true },
        headerText: { type: "string" },
        footerText: { type: "string" },
        strictMode: { type: "boolean" },
        imageRefs: {
          type: "object",
          additionalProperties: { type: "string", minLength: 1 },
        },
        archivalProfile: { type: "string", enum: ["PDF/A-2b"] },
      },
    },
  },
  {
    name: "mdx_to_pdf",
    description:
      "Compile a non-executing MDX string (frontmatter, Markdown, and safe built-in JSX components) into a vector PDF.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["mdx"],
      properties: {
        mdx: { type: "string", minLength: 1, maxLength: 2_097_152 },
        pageSize: {
          type: "string",
          enum: ["A4", "Letter", "Legal", "A3", "A5"],
        },
        expressionPolicy: {
          type: "string",
          enum: ["inert-text", "strip", "reject"],
        },
        includeFrontmatterHeader: { type: "boolean" },
      },
    },
  },
  {
    name: "pdf_to_mdx",
    description:
      "Extract a PDF document into valid non-executing MDX with optional YAML frontmatter.",
    inputSchema: {
      type: "object",
      additionalProperties: false,
      required: ["fileRef"],
      properties: {
        fileRef: { type: "string", minLength: 1 },
        password: { type: "string" },
        includeFrontmatter: { type: "boolean" },
        startPage: { type: "integer", minimum: 0 },
        endPage: { type: "integer", minimum: 0 },
      },
    },
  },
];
