import { createReadStream, existsSync, statSync } from "node:fs";
import path from "node:path";
import type { Plugin, ViteDevServer } from "vite";

const SAMPLES: Readonly<
  Record<string, { readonly file: string; readonly mime: string }>
> = {
  "/__samples/sample.pdf": {
    file: "sample (1).pdf",
    mime: "application/pdf",
  },
};

function resolveSampleDir(configRoot: string): string {
  return path.resolve(configRoot, "../../../_sample");
}

function attachSampleRoutes(server: ViteDevServer, sampleDir: string): void {
  server.middlewares.use((req, res, next) => {
    const reqPath = (req.url ?? "").split("?")[0] ?? "";
    const entry = SAMPLES[reqPath];
    if (!entry) {
      next();
      return;
    }
    const filePath = path.join(sampleDir, entry.file);
    if (!existsSync(filePath)) {
      res.statusCode = 404;
      res.end("Sample file not found");
      return;
    }
    const stat = statSync(filePath);
    res.statusCode = 200;
    res.setHeader("Content-Type", entry.mime);
    res.setHeader("Content-Length", String(stat.size));
    res.setHeader("Cache-Control", "no-store");
    createReadStream(filePath).pipe(res);
  });
}

export function pdfSamplePlugin(): Plugin {
  let sampleDir = "";
  return {
    name: "zealakit-pdf-samples",
    config(userConfig) {
      const root = userConfig.root ?? process.cwd();
      sampleDir = resolveSampleDir(root);
      return {
        optimizeDeps: {
          exclude: [
            "@zealakit/pdf",
            "@zealakit/pdf/render",
            "@zealakit/pdf/html",
            "@zealakit/pdf/diff",
            "@zealakit/pdf/sign",
          ],
        },
        server: {
          fs: {
            allow: [path.resolve(root, "../.."), sampleDir],
          },
        },
      };
    },
    configureServer(server) {
      attachSampleRoutes(
        server,
        sampleDir || resolveSampleDir(server.config.root),
      );
    },
    configurePreviewServer(server) {
      attachSampleRoutes(
        server as unknown as ViteDevServer,
        sampleDir || resolveSampleDir(server.config.root),
      );
    },
  };
}
