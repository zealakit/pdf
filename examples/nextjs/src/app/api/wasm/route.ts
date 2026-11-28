import { existsSync, readFileSync } from "node:fs";
import path from "node:path";

export const runtime = "nodejs";

const WASM_FILES: Readonly<Record<string, string>> = {
  core: "../../packages/pdf/wasm/pdf_core_wasm.wasm",
  render: "../../packages/pdf/wasm/pdf_render_wasm.wasm",
};

export async function GET(request: Request): Promise<Response> {
  const key = new URL(request.url).searchParams.get("name") ?? "core";
  const rel = WASM_FILES[key];
  if (!rel) {
    return new Response("Unknown wasm", { status: 404 });
  }
  const filePath = path.resolve(process.cwd(), rel);
  if (!existsSync(filePath)) {
    return new Response("Wasm not found", { status: 404 });
  }
  const bytes = readFileSync(filePath);
  return new Response(bytes, {
    status: 200,
    headers: {
      "Content-Type": "application/wasm",
      "Cache-Control": "no-store",
    },
  });
}
