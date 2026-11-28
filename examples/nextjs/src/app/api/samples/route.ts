import { existsSync, readFileSync } from "node:fs";
import path from "node:path";

export const runtime = "nodejs";

const SAMPLES: Readonly<
  Record<string, { readonly file: string; readonly mime: string }>
> = {
  pdf: { file: "sample (1).pdf", mime: "application/pdf" },
};

export async function GET(request: Request): Promise<Response> {
  const key = new URL(request.url).searchParams.get("name") ?? "pdf";
  const entry = SAMPLES[key];
  if (!entry) {
    return new Response("Unknown sample", { status: 404 });
  }
  const filePath = path.resolve(process.cwd(), "../../../_sample", entry.file);
  if (!existsSync(filePath)) {
    return new Response("Sample missing", { status: 404 });
  }
  const bytes = readFileSync(filePath);
  return new Response(bytes, {
    status: 200,
    headers: {
      "Content-Type": entry.mime,
      "Content-Length": String(bytes.byteLength),
      "Cache-Control": "no-store",
    },
  });
}
