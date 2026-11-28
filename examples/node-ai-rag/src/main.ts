import { PDF_TOOL_DEFINITIONS } from "@zealakit/pdf/tools";

export function listAllPdfAiTools(): readonly string[] {
  return PDF_TOOL_DEFINITIONS.map((t) => t.name);
}
