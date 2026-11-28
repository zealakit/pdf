import { extractText, generatePdf, inspectPdf } from "@zealakit/pdf";
import { PDF_TOOL_DEFINITIONS } from "@zealakit/pdf/tools";

const bytes = await generatePdf({
  title: "Quarterly Report",
  blocks: [
    { kind: "heading", text: "Executive Summary", level: 1 },
    {
      kind: "paragraph",
      text: "Local Rust/Wasm PDF generation and text extraction.",
    },
  ],
});

const inspection = await inspectPdf(bytes);
const text = await extractText(bytes);
const tools = PDF_TOOL_DEFINITIONS.map((t) => t.name);

console.log(
  JSON.stringify({ tools, pageCount: inspection.pageCount, text }, null, 2),
);
