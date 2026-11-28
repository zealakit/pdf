import {
  exportTableToPdf,
  extractText,
  generatePdf,
  getAnnotations,
  inspectPdf,
  openPdf,
} from "@zealakit/pdf";
import { convertHtmlToPdfWithReport } from "@zealakit/pdf/html";
import { PDF_TOOL_DEFINITIONS } from "@zealakit/pdf/tools";

const bytes = await generatePdf({
  title: "Quarterly Report",
  blocks: [
    { kind: "heading", text: "Executive Summary", level: 1 },
    {
      kind: "paragraph",
      text: "Local Rust/Wasm PDF generation, round-trip editing, and text extraction.",
    },
  ],
});

const doc = await openPdf(bytes);
const editedBytes = await doc.applyEditsAndExport({
  annotations: [
    {
      kind: "note",
      id: "demo-note",
      pageUid: "p0",
      pageIndex: 0,
      pointPt: { x: 80, y: 700 },
      content: "Reviewed locally",
      color: "#facc15",
    },
  ],
});
await doc.dispose();

const htmlReport = await convertHtmlToPdfWithReport(
  "<h1>Báo cáo Vector HTML</h1><p>Xuất PDF chuẩn vector với Tiếng Việt.</p>",
);
const tableBytes = await exportTableToPdf(
  { title: "Metrics" },
  {
    getColumns: () => [
      { key: "metric", header: "Metric", widthPt: 200 },
      { key: "value", header: "Value", widthPt: 150 },
    ],
    getRows: () => [{ metric: "Latency", value: "12 ms" }],
  },
);

const inspection = await inspectPdf(editedBytes);
const annotations = await getAnnotations(editedBytes);
const text = await extractText(htmlReport.pdfBytes);
const tools = PDF_TOOL_DEFINITIONS.map((t) => t.name);

console.log(
  JSON.stringify(
    {
      tools,
      pageCount: inspection.pageCount,
      annotationCount: annotations.length,
      htmlPages: htmlReport.pageCount,
      tableByteLength: tableBytes.byteLength,
      text,
    },
    null,
    2,
  ),
);
