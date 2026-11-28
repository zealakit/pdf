import { existsSync, readdirSync, readFileSync } from "node:fs";
import http from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";

const HOST = "127.0.0.1";
const PORT = Number(process.env["MONITOR_PORT"] ?? 4177);
const monitorDir = path.dirname(fileURLToPath(import.meta.url));
const rootDir = path.dirname(monitorDir);

type ManifestSummary = {
  readonly id: string;
  readonly name: string;
  readonly version: string;
  readonly private: boolean;
  readonly dependencies: Readonly<Record<string, string>>;
  readonly peerDependencies: Readonly<Record<string, string>>;
  readonly devDependencies: Readonly<Record<string, string>>;
};

function readManifest(id: string, filePath: string): ManifestSummary {
  const parsed = JSON.parse(readFileSync(filePath, "utf8")) as {
    readonly name?: string;
    readonly version?: string;
    readonly private?: boolean;
    readonly dependencies?: Readonly<Record<string, string>>;
    readonly peerDependencies?: Readonly<Record<string, string>>;
    readonly devDependencies?: Readonly<Record<string, string>>;
  };
  return {
    id,
    name: parsed.name ?? id,
    version: parsed.version ?? "unknown",
    private: parsed.private ?? false,
    dependencies: parsed.dependencies ?? {},
    peerDependencies: parsed.peerDependencies ?? {},
    devDependencies: parsed.devDependencies ?? {},
  };
}

function collectManifests(): readonly ManifestSummary[] {
  const out: ManifestSummary[] = [
    readManifest(".", path.join(rootDir, "package.json")),
  ];
  const packagesDir = path.join(rootDir, "packages");
  if (existsSync(packagesDir)) {
    for (const name of readdirSync(packagesDir).sort()) {
      const p = path.join(packagesDir, name, "package.json");
      if (existsSync(p)) out.push(readManifest(`packages/${name}`, p));
    }
  }
  return out;
}

function isLocalHostHeader(hostHeader: string | undefined): boolean {
  if (!hostHeader) return false;
  return /^(?:127\.0\.0\.1|localhost)(?::\d+)?$/i.test(hostHeader.trim());
}

const server = http.createServer((req, res) => {
  if (!isLocalHostHeader(req.headers.host)) {
    res.writeHead(403, { "content-type": "application/json" });
    res.end(JSON.stringify({ error: "Forbidden host" }));
    return;
  }
  const url = req.url ?? "/";
  if (url === "/api/manifests") {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify({ manifests: collectManifests() }));
    return;
  }
  if (url === "/" || url === "/index.html") {
    res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
    res.end(readFileSync(path.join(monitorDir, "index.html"), "utf8"));
    return;
  }
  res.writeHead(404, { "content-type": "application/json" });
  res.end(JSON.stringify({ error: "Not found" }));
});

server.listen(PORT, HOST, () => {
  console.log(`pdf monitor listening on http://${HOST}:${PORT}`);
});
