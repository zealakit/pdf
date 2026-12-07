/**
 * Local Dependency Monitor for Zealakit PDF
 * (root + packages/* + Cargo.toml + crates/*; examples/ excluded).
 *
 *   pnpm monitor
 *   → http://127.0.0.1:4177
 */
import { execFile } from "node:child_process";
import fs from "node:fs";
import fsp from "node:fs/promises";
import {
  createServer,
  type IncomingMessage,
  type ServerResponse,
} from "node:http";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const HOST = "127.0.0.1";
const ENV_PORT = Number(process.env["MONITOR_PORT"]);
const PREFERRED_PORT =
  Number.isInteger(ENV_PORT) && ENV_PORT > 0 && ENV_PORT < 65536
    ? ENV_PORT
    : 4177;
const INDEX_HTML = path.join(__dirname, "index.html");
const MAX_JSON_BODY_BYTES = 1024 * 1024;
const CRATES_IO_USER_AGENT =
  "zealakit-pdf-dependency-monitor (https://github.com/zealakit/pdf)";

type Ecosystem = "node" | "rust";

type NodeDepType =
  | "dependencies"
  | "devDependencies"
  | "peerDependencies"
  | "optionalDependencies";

type CargoDepType =
  | "dependencies"
  | "dev-dependencies"
  | "build-dependencies"
  | "workspace.dependencies";

type DepType = NodeDepType | CargoDepType;

type ManifestInfo = {
  id: string;
  name: string;
  label: string;
  ecosystem: Ecosystem;
  relativePackageJson: string;
  absolutePackageJson: string;
};

type DeclaredDependency = {
  id: string;
  dependency: string;
  manifestId: string;
  packageName: string;
  depType: DepType;
  declared: string;
  resolved: string | null;
  ecosystem: Ecosystem;
  local: boolean;
};

type UpdateClass =
  | "up-to-date"
  | "patch-available"
  | "minor-available"
  | "major-available"
  | "deprecated"
  | "registry-check-failed"
  | "skipped";

type RegistryInfo = {
  latest: string | null;
  latestPatch: string | null;
  latestMinor: string | null;
  latestMajor: string | null;
  versions: string[];
  deprecated: boolean | string | null;
  classification: UpdateClass;
  error?: string | undefined;
};

type DependencyRow = DeclaredDependency & {
  registry: RegistryInfo;
};

type UpdateRequest = {
  manifestId: string;
  dependency: string;
  depType: DepType;
  targetVersion: string;
  preserveRange?: boolean | undefined;
};

type SemVer = {
  major: number;
  minor: number;
  patch: number;
  prerelease: string | null;
  raw: string;
};

const NODE_DEP_TYPES: NodeDepType[] = [
  "dependencies",
  "devDependencies",
  "peerDependencies",
  "optionalDependencies",
];

const CARGO_DEP_TYPES: CargoDepType[] = [
  "dependencies",
  "dev-dependencies",
  "build-dependencies",
  "workspace.dependencies",
];

const ALL_DEP_TYPES: DepType[] = [...NODE_DEP_TYPES, ...CARGO_DEP_TYPES];

const registryCache = new Map<
  string,
  { ok: true; info: RegistryInfo } | { ok: false; error: string }
>();

let lastRegistryCheckAt: string | null = null;

function sendJson(res: ServerResponse, status: number, body: unknown): void {
  const payload = JSON.stringify(body);
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Cache-Control": "no-store",
    "Content-Length": Buffer.byteLength(payload),
  });
  res.end(payload);
}

function sendText(
  res: ServerResponse,
  status: number,
  body: string,
  contentType: string,
): void {
  res.writeHead(status, {
    "Content-Type": contentType,
    "Cache-Control": "no-store",
    "Content-Length": Buffer.byteLength(body),
  });
  res.end(body);
}

async function readJsonBody(req: IncomingMessage): Promise<unknown> {
  const chunks: Buffer[] = [];
  let totalBytes = 0;
  for await (const chunk of req) {
    const buf = Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk);
    totalBytes += buf.byteLength;
    if (totalBytes > MAX_JSON_BODY_BYTES) {
      throw new Error(`Request body exceeds ${MAX_JSON_BODY_BYTES} bytes`);
    }
    chunks.push(buf);
  }
  const raw = Buffer.concat(chunks, totalBytes).toString("utf8").trim();
  if (!raw) return {};
  return JSON.parse(raw) as unknown;
}

function isLocalHost(req: IncomingMessage): boolean {
  const host = (req.headers.host ?? "").split(":")[0]?.toLowerCase();
  return host === "127.0.0.1" || host === "localhost";
}

export function isAllowedMutationRequest(req: IncomingMessage): boolean {
  const origin = req.headers.origin;
  if (origin !== undefined) {
    try {
      const parsed = new URL(origin);
      if (
        parsed.protocol !== "http:" ||
        (parsed.hostname !== "127.0.0.1" && parsed.hostname !== "localhost")
      ) {
        return false;
      }
    } catch {
      return false;
    }
  }

  const secFetchSite = req.headers["sec-fetch-site"];
  if (
    typeof secFetchSite === "string" &&
    secFetchSite !== "same-origin" &&
    secFetchSite !== "none"
  ) {
    return false;
  }

  const contentType = req.headers["content-type"] ?? "";
  const mediaType = contentType.split(";")[0]?.trim().toLowerCase() ?? "";
  return mediaType === "application/json";
}

function readCargoPackageName(cargoTomlPath: string, fallback: string): string {
  const content = fs.readFileSync(cargoTomlPath, "utf8");
  let inPackage = false;
  for (const rawLine of content.split("\n")) {
    const line = rawLine.replace(/#.*$/, "").trim();
    if (!line) continue;
    const section = /^\[([^\]]+)\]$/.exec(line);
    if (section) {
      inPackage = section[1]?.trim() === "package";
      continue;
    }
    if (!inPackage) continue;
    const nameMatch = /^name\s*=\s*"([^"]+)"/.exec(line);
    if (nameMatch?.[1]) {
      return nameMatch[1];
    }
  }
  return fallback;
}

function discoverManifests(): ManifestInfo[] {
  const manifests: ManifestInfo[] = [];

  const rootPkg = path.join(ROOT, "package.json");
  if (fs.existsSync(rootPkg)) {
    const json = JSON.parse(fs.readFileSync(rootPkg, "utf8")) as {
      name?: string;
    };
    manifests.push({
      id: ".",
      name: json.name ?? "@zealakit/pdf-monorepo",
      label: "Root",
      ecosystem: "node",
      relativePackageJson: "package.json",
      absolutePackageJson: rootPkg,
    });
  }

  const packagesDir = path.join(ROOT, "packages");
  if (fs.existsSync(packagesDir)) {
    for (const dirName of fs
      .readdirSync(packagesDir, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name)
      .sort()) {
      if (dirName === "examples") continue;
      const absolutePackageJson = path.join(
        packagesDir,
        dirName,
        "package.json",
      );
      if (!fs.existsSync(absolutePackageJson)) continue;
      const json = JSON.parse(fs.readFileSync(absolutePackageJson, "utf8")) as {
        name?: string;
      };
      manifests.push({
        id: `packages/${dirName}`,
        name: json.name ?? dirName,
        label: json.name ?? dirName,
        ecosystem: "node",
        relativePackageJson: `packages/${dirName}/package.json`,
        absolutePackageJson,
      });
    }
  }

  const rootCargo = path.join(ROOT, "Cargo.toml");
  if (fs.existsSync(rootCargo)) {
    manifests.push({
      id: "cargo:.",
      name: "zealakit-pdf-workspace",
      label: "Cargo Workspace",
      ecosystem: "rust",
      relativePackageJson: "Cargo.toml",
      absolutePackageJson: rootCargo,
    });
  }

  const cratesDir = path.join(ROOT, "crates");
  if (fs.existsSync(cratesDir)) {
    for (const dirName of fs
      .readdirSync(cratesDir, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name)
      .sort()) {
      const absoluteCargo = path.join(cratesDir, dirName, "Cargo.toml");
      if (!fs.existsSync(absoluteCargo)) continue;
      const crateName = readCargoPackageName(absoluteCargo, dirName);
      manifests.push({
        id: `crates/${dirName}`,
        name: crateName,
        label: crateName,
        ecosystem: "rust",
        relativePackageJson: `crates/${dirName}/Cargo.toml`,
        absolutePackageJson: absoluteCargo,
      });
    }
  }

  return manifests;
}

function assertApprovedManifest(manifestId: string): ManifestInfo {
  const manifests = discoverManifests();
  const match = manifests.find((item) => item.id === manifestId);
  if (!match) {
    throw new Error(`Unknown or disallowed manifest id: ${manifestId}`);
  }
  if (
    match.id.startsWith("examples") ||
    match.relativePackageJson.includes("examples/")
  ) {
    throw new Error("examples/ manifests are excluded");
  }
  return match;
}

export function parseSemVer(input: string): SemVer | null {
  const match =
    /^(?:\^|~|>=|<=|>|<|=|v)?(\d+)\.(\d+)(?:\.(\d+))?(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?$/.exec(
      input.trim(),
    );
  if (!match) return null;
  const major = Number(match[1]);
  const minor = Number(match[2]);
  const patch = match[3] !== undefined ? Number(match[3]) : 0;
  const prerelease = match[4] ?? null;
  return {
    major,
    minor,
    patch,
    prerelease,
    raw: `${major}.${minor}.${patch}${prerelease ? `-${prerelease}` : ""}`,
  };
}

function parseExactSemVer(input: string): SemVer | null {
  const match = /^v?(\d+)\.(\d+)\.(\d+)(?:-([0-9A-Za-z.-]+))?$/.exec(
    input.trim(),
  );
  if (!match) return null;
  return {
    major: Number(match[1]),
    minor: Number(match[2]),
    patch: Number(match[3]),
    prerelease: match[4] ?? null,
    raw: `${match[1]}.${match[2]}.${match[3]}${match[4] ? `-${match[4]}` : ""}`,
  };
}

function compareSemVer(a: SemVer, b: SemVer): number {
  if (a.major !== b.major) return a.major - b.major;
  if (a.minor !== b.minor) return a.minor - b.minor;
  if (a.patch !== b.patch) return a.patch - b.patch;
  if (a.prerelease === b.prerelease) return 0;
  if (a.prerelease === null) return 1;
  if (b.prerelease === null) return -1;
  return a.prerelease.localeCompare(b.prerelease);
}

function maxStable(
  versions: string[],
  predicate?: (v: SemVer) => boolean,
): string | null {
  let best: SemVer | null = null;
  for (const version of versions) {
    const parsed = parseExactSemVer(version);
    if (!parsed || parsed.prerelease) continue;
    if (predicate && !predicate(parsed)) continue;
    if (!best || compareSemVer(parsed, best) > 0) best = parsed;
  }
  return best?.raw ?? null;
}

function isSkippableSpec(spec: string): boolean {
  return (
    spec.startsWith("workspace:") ||
    spec.startsWith("path:") ||
    spec.startsWith("file:") ||
    spec.startsWith("link:") ||
    spec.startsWith("portal:") ||
    spec.startsWith("catalog:") ||
    spec.includes("://") ||
    spec.startsWith("git+")
  );
}

function preserveRange(current: string, nextExact: string): string {
  if (current.startsWith("^")) return `^${nextExact}`;
  if (current.startsWith("~")) return `~${nextExact}`;
  return nextExact;
}

function effectiveBaseline(
  declared: string,
  resolved: string | null,
  ecosystem: Ecosystem,
): string {
  if (ecosystem === "rust" && resolved) {
    const parsedResolved = parseExactSemVer(resolved);
    const parsedDeclared = parseSemVer(declared);
    if (
      parsedResolved &&
      parsedDeclared &&
      compareSemVer(parsedResolved, parsedDeclared) >= 0
    ) {
      return parsedResolved.raw;
    }
  }
  return declared;
}

function classify(
  baselineSpec: string,
  info: Omit<RegistryInfo, "classification" | "error">,
  ecosystem: Ecosystem,
): UpdateClass {
  if (info.deprecated) return "deprecated";
  if (!info.latest) return "registry-check-failed";
  const current = parseSemVer(baselineSpec);
  const latest = parseSemVer(info.latest);
  if (!current || !latest) return "registry-check-failed";
  if (compareSemVer(latest, current) <= 0) return "up-to-date";
  if (latest.major > current.major) return "major-available";
  if (
    ecosystem === "rust" &&
    current.major === 0 &&
    latest.minor > current.minor
  ) {
    return "major-available";
  }
  if (latest.minor > current.minor) return "minor-available";
  return "patch-available";
}

function computeRangeTargets(
  versions: string[],
  baselineSpec: string,
  ecosystem: Ecosystem,
): {
  latestPatch: string | null;
  latestMinor: string | null;
  latestMajor: string | null;
} {
  const baseline = parseSemVer(baselineSpec);
  const latestPatch = baseline
    ? maxStable(
        versions,
        (v) => v.major === baseline.major && v.minor === baseline.minor,
      )
    : null;
  const latestMinor = baseline
    ? maxStable(versions, (v) =>
        ecosystem === "rust" && baseline.major === 0
          ? v.major === 0 && v.minor === baseline.minor
          : v.major === baseline.major,
      )
    : null;
  const latestMajor = maxStable(versions);
  return { latestPatch, latestMinor, latestMajor };
}

async function fetchNpmRegistry(
  dependency: string,
  declared: string,
  resolved: string | null,
): Promise<RegistryInfo> {
  if (isSkippableSpec(declared)) {
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "skipped",
      error: "Non-registry version specification",
    };
  }

  const cacheKey = `node::${dependency}`;
  const baselineSpec = effectiveBaseline(declared, resolved, "node");
  const cached = registryCache.get(cacheKey);
  if (cached?.ok) {
    const targets = computeRangeTargets(
      cached.info.versions,
      baselineSpec,
      "node",
    );
    const merged = { ...cached.info, ...targets };
    return {
      ...merged,
      classification: classify(baselineSpec, merged, "node"),
    };
  }
  if (cached && !cached.ok) {
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "registry-check-failed",
      error: cached.error,
    };
  }

  const encoded = dependency
    .split("/")
    .map((part) => encodeURIComponent(part))
    .join("/");

  try {
    const response = await fetch(`https://registry.npmjs.org/${encoded}`, {
      headers: { Accept: "application/json" },
    });
    if (!response.ok) {
      const error = `Registry HTTP ${response.status} for ${dependency}`;
      registryCache.set(cacheKey, { ok: false, error });
      return {
        latest: null,
        latestPatch: null,
        latestMinor: null,
        latestMajor: null,
        versions: [],
        deprecated: null,
        classification: "registry-check-failed",
        error,
      };
    }

    const doc = (await response.json()) as {
      "dist-tags"?: { latest?: string };
      versions?: Record<string, { deprecated?: string }>;
      deprecated?: string;
    };

    const versions = Object.keys(doc.versions ?? {})
      .filter((version) => {
        const parsed = parseExactSemVer(version);
        return Boolean(parsed && !parsed.prerelease);
      })
      .sort((a, b) => {
        const pa = parseExactSemVer(a);
        const pb = parseExactSemVer(b);
        if (!pa || !pb) return a.localeCompare(b);
        return compareSemVer(pb, pa);
      });
    const latest = doc["dist-tags"]?.latest ?? maxStable(versions);
    const targets = computeRangeTargets(versions, baselineSpec, "node");
    const deprecated =
      (latest && doc.versions?.[latest]?.deprecated) || doc.deprecated || false;

    const base: Omit<RegistryInfo, "classification" | "error"> = {
      latest: latest ?? null,
      ...targets,
      versions,
      deprecated: deprecated === false ? false : deprecated,
    };

    registryCache.set(cacheKey, {
      ok: true,
      info: { ...base, classification: "up-to-date" },
    });

    return {
      ...base,
      classification: classify(baselineSpec, base, "node"),
    };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    registryCache.set(cacheKey, { ok: false, error: message });
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "registry-check-failed",
      error: message,
    };
  }
}

async function fetchCratesRegistry(
  crateName: string,
  declared: string,
  resolved: string | null,
): Promise<RegistryInfo> {
  if (isSkippableSpec(declared)) {
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "skipped",
      error: "Workspace or local path crate dependency",
    };
  }

  const cacheKey = `rust::${crateName}`;
  const baselineSpec = effectiveBaseline(declared, resolved, "rust");
  const cached = registryCache.get(cacheKey);
  if (cached?.ok) {
    const targets = computeRangeTargets(
      cached.info.versions,
      baselineSpec,
      "rust",
    );
    const merged = { ...cached.info, ...targets };
    return {
      ...merged,
      classification: classify(baselineSpec, merged, "rust"),
    };
  }
  if (cached && !cached.ok) {
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "registry-check-failed",
      error: cached.error,
    };
  }

  try {
    const response = await fetch(
      `https://crates.io/api/v1/crates/${encodeURIComponent(crateName)}`,
      {
        headers: {
          Accept: "application/json",
          "User-Agent": CRATES_IO_USER_AGENT,
        },
      },
    );
    if (!response.ok) {
      const error = `crates.io HTTP ${response.status} for ${crateName}`;
      registryCache.set(cacheKey, { ok: false, error });
      return {
        latest: null,
        latestPatch: null,
        latestMinor: null,
        latestMajor: null,
        versions: [],
        deprecated: null,
        classification: "registry-check-failed",
        error,
      };
    }

    const doc = (await response.json()) as {
      crate?: { max_stable_version?: string | null; max_version?: string };
      versions?: Array<{ num?: string; yanked?: boolean }>;
    };

    const versions = (doc.versions ?? [])
      .filter((entry) => {
        if (entry.yanked || !entry.num) return false;
        const parsed = parseExactSemVer(entry.num);
        return Boolean(parsed && !parsed.prerelease);
      })
      .map((entry) => entry.num ?? "")
      .sort((a, b) => {
        const pa = parseExactSemVer(a);
        const pb = parseExactSemVer(b);
        if (!pa || !pb) return a.localeCompare(b);
        return compareSemVer(pb, pa);
      });

    const latest =
      doc.crate?.max_stable_version ??
      maxStable(versions) ??
      doc.crate?.max_version ??
      null;
    const targets = computeRangeTargets(versions, baselineSpec, "rust");

    const base: Omit<RegistryInfo, "classification" | "error"> = {
      latest,
      ...targets,
      versions,
      deprecated: false,
    };

    registryCache.set(cacheKey, {
      ok: true,
      info: { ...base, classification: "up-to-date" },
    });

    return {
      ...base,
      classification: classify(baselineSpec, base, "rust"),
    };
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    registryCache.set(cacheKey, { ok: false, error: message });
    return {
      latest: null,
      latestPatch: null,
      latestMinor: null,
      latestMajor: null,
      versions: [],
      deprecated: null,
      classification: "registry-check-failed",
      error: message,
    };
  }
}

async function fetchRegistry(
  ecosystem: Ecosystem,
  dependency: string,
  declared: string,
  resolved: string | null,
): Promise<RegistryInfo> {
  if (ecosystem === "rust") {
    return fetchCratesRegistry(dependency, declared, resolved);
  }
  return fetchNpmRegistry(dependency, declared, resolved);
}

function readResolvedFromLockfile(): Map<string, string> {
  const lockPath = path.join(ROOT, "pnpm-lock.yaml");
  const resolved = new Map<string, string>();
  if (!fs.existsSync(lockPath)) return resolved;

  const text = fs.readFileSync(lockPath, "utf8");
  const lines = text.split("\n");
  let inImporters = false;
  let currentImporter: string | null = null;
  let inDepBlock = false;

  for (const line of lines) {
    if (line === "importers:") {
      inImporters = true;
      continue;
    }
    if (inImporters && /^\S/.test(line) && line !== "importers:") {
      // pnpm 12 can emit more than one importers/packages pair (the first one
      // only carries configDependencies). Keep scanning the file so the real
      // workspace importers later in the lockfile are not skipped.
      inImporters = false;
      currentImporter = null;
      inDepBlock = false;
      continue;
    }
    if (!inImporters) continue;

    const importerMatch = /^ {2}(\.|packages\/[^:]+):$/.exec(line);
    if (importerMatch) {
      currentImporter = importerMatch[1] ?? null;
      inDepBlock = false;
      continue;
    }

    if (
      currentImporter &&
      /^ {4}(dependencies|devDependencies|peerDependencies|optionalDependencies):$/.test(
        line,
      )
    ) {
      inDepBlock = true;
      continue;
    }

    if (currentImporter && /^ {4}\S/.test(line)) {
      inDepBlock = false;
    }

    if (!currentImporter || !inDepBlock) continue;

    const nameMatch = /^ {6}(.+):$/.exec(line);
    if (nameMatch) {
      const depName = nameMatch[1]?.replace(/^['"]|['"]$/g, "") ?? "";
      resolved.set(`${currentImporter}::pending`, depName);
      continue;
    }

    const versionMatch = /^ {8}version:\s+(.+)$/.exec(line);
    if (versionMatch) {
      const depName = resolved.get(`${currentImporter}::pending`);
      if (depName) {
        let version = versionMatch[1]?.trim() ?? "";
        version = version.replace(/^['"]|['"]$/g, "");
        version = version.split("(")[0]?.trim() ?? version;
        resolved.set(`${currentImporter}::${depName}`, version);
        resolved.delete(`${currentImporter}::pending`);
      }
    }
  }

  return resolved;
}

function readResolvedFromCargoLock(): Map<string, string[]> {
  const lockPath = path.join(ROOT, "Cargo.lock");
  const resolved = new Map<string, string[]>();
  if (!fs.existsSync(lockPath)) return resolved;

  const text = fs.readFileSync(lockPath, "utf8");
  const lines = text.split("\n");
  let inPackage = false;
  let currentName: string | null = null;

  for (const rawLine of lines) {
    const line = rawLine.trim();
    if (line === "[[package]]") {
      inPackage = true;
      currentName = null;
      continue;
    }
    if (line.startsWith("[") && line !== "[[package]]") {
      inPackage = false;
      currentName = null;
      continue;
    }
    if (!inPackage) continue;
    const nameMatch = /^name\s*=\s*"([^"]+)"/.exec(line);
    if (nameMatch?.[1]) {
      currentName = nameMatch[1];
      continue;
    }
    const verMatch = /^version\s*=\s*"([^"]+)"/.exec(line);
    if (verMatch?.[1] && currentName) {
      const list = resolved.get(currentName) ?? [];
      list.push(verMatch[1]);
      resolved.set(currentName, list);
      currentName = null;
    }
  }

  return resolved;
}

function pickCargoLockVersion(
  candidates: string[] | undefined,
  declared: string,
): string | null {
  if (!candidates || candidates.length === 0) return null;
  if (candidates.length === 1) return candidates[0] ?? null;

  const base = parseSemVer(declared);
  if (base) {
    const matching = candidates.filter((v) => {
      const parsed = parseExactSemVer(v);
      if (!parsed) return false;
      if (base.major === 0) {
        return parsed.major === 0 && parsed.minor === base.minor;
      }
      return parsed.major === base.major;
    });
    if (matching.length > 0) {
      return maxStable(matching) ?? matching[0] ?? null;
    }
  }
  return maxStable(candidates) ?? candidates[0] ?? null;
}

function parseCargoDeclarations(
  manifest: ManifestInfo,
  cargoLock: Map<string, string[]>,
): DeclaredDependency[] {
  const content = fs.readFileSync(manifest.absolutePackageJson, "utf8");
  const lines = content.split("\n");
  const rows: DeclaredDependency[] = [];

  let currentSection: CargoDepType | null = null;
  let i = 0;

  while (i < lines.length) {
    const rawLine = lines[i] ?? "";
    const stripped = rawLine.replace(/#.*$/, "").trim();
    i += 1;

    if (!stripped) continue;

    const sectionMatch = /^\[([^\]]+)\]$/.exec(stripped);
    if (sectionMatch) {
      const header = sectionMatch[1]?.trim() ?? "";
      if (CARGO_DEP_TYPES.includes(header as CargoDepType)) {
        currentSection = header as CargoDepType;
      } else {
        currentSection = null;
      }
      continue;
    }

    if (!currentSection) continue;

    // Handle `crate.workspace = true`
    const wsDotMatch = /^([A-Za-z0-9_-]+)\.workspace\s*=\s*true$/.exec(
      stripped,
    );
    if (wsDotMatch?.[1]) {
      const depName = wsDotMatch[1];
      rows.push({
        id: `${manifest.id}::${currentSection}::${depName}`,
        dependency: depName,
        manifestId: manifest.id,
        packageName: manifest.name,
        depType: currentSection,
        declared: "workspace:true",
        resolved: pickCargoLockVersion(cargoLock.get(depName), "0.0.0"),
        ecosystem: "rust",
        local: true,
      });
      continue;
    }

    // Handle `crate = "version"`
    const simpleMatch = /^([A-Za-z0-9_-]+)\s*=\s*"([^"]+)"$/.exec(stripped);
    if (simpleMatch?.[1] && simpleMatch[2]) {
      const depName = simpleMatch[1];
      const version = simpleMatch[2];
      rows.push({
        id: `${manifest.id}::${currentSection}::${depName}`,
        dependency: depName,
        manifestId: manifest.id,
        packageName: manifest.name,
        depType: currentSection,
        declared: version,
        resolved: pickCargoLockVersion(cargoLock.get(depName), version),
        ecosystem: "rust",
        local: isSkippableSpec(version),
      });
      continue;
    }

    // Handle `crate = { ... }` (single-line or multi-line)
    const tableStartMatch = /^([A-Za-z0-9_-]+)\s*=\s*(\{.*)$/.exec(stripped);
    if (tableStartMatch?.[1] && tableStartMatch[2]) {
      const keyName = tableStartMatch[1];
      let tableText = tableStartMatch[2];
      let braceDepth =
        (tableText.match(/\{/g)?.length ?? 0) -
        (tableText.match(/\}/g)?.length ?? 0);

      while (braceDepth > 0 && i < lines.length) {
        const nextLine = (lines[i] ?? "").replace(/#.*$/, "").trim();
        i += 1;
        tableText += ` ${nextLine}`;
        braceDepth +=
          (nextLine.match(/\{/g)?.length ?? 0) -
          (nextLine.match(/\}/g)?.length ?? 0);
      }

      const pkgRename = /\bpackage\s*=\s*"([^"]+)"/.exec(tableText)?.[1];
      const depName = pkgRename ?? keyName;
      const versionMatch = /\bversion\s*=\s*"([^"]+)"/.exec(tableText)?.[1];
      const pathMatch = /\bpath\s*=\s*"([^"]+)"/.exec(tableText)?.[1];
      const gitMatch = /\bgit\s*=\s*"([^"]+)"/.exec(tableText)?.[1];
      const isWorkspace = /\bworkspace\s*=\s*true\b/.test(tableText);

      let declared: string;
      let local = false;
      if (isWorkspace) {
        declared = "workspace:true";
        local = true;
      } else if (pathMatch) {
        declared = `path:${pathMatch}`;
        local = true;
      } else if (gitMatch) {
        declared = `git+${gitMatch}`;
        local = true;
      } else if (versionMatch) {
        declared = versionMatch;
      } else {
        continue;
      }

      rows.push({
        id: `${manifest.id}::${currentSection}::${depName}`,
        dependency: depName,
        manifestId: manifest.id,
        packageName: manifest.name,
        depType: currentSection,
        declared,
        resolved: pickCargoLockVersion(cargoLock.get(depName), declared),
        ecosystem: "rust",
        local,
      });
    }
  }

  return rows;
}

function listDeclarations(): DeclaredDependency[] {
  const manifests = discoverManifests();
  const lockResolved = readResolvedFromLockfile();
  const cargoLock = readResolvedFromCargoLock();
  const rows: DeclaredDependency[] = [];

  for (const manifest of manifests) {
    if (manifest.ecosystem === "rust") {
      rows.push(...parseCargoDeclarations(manifest, cargoLock));
      continue;
    }

    const json = JSON.parse(
      fs.readFileSync(manifest.absolutePackageJson, "utf8"),
    ) as Record<string, Record<string, string> | undefined>;

    for (const depType of NODE_DEP_TYPES) {
      const block = json[depType];
      if (!block) continue;
      for (const [dependency, declared] of Object.entries(block)) {
        rows.push({
          id: `${manifest.id}::${depType}::${dependency}`,
          dependency,
          manifestId: manifest.id,
          packageName: manifest.name,
          depType,
          declared,
          resolved: lockResolved.get(`${manifest.id}::${dependency}`) ?? null,
          ecosystem: "node",
          local: isSkippableSpec(declared),
        });
      }
    }
  }

  return rows.sort((a, b) => a.id.localeCompare(b.id));
}

async function buildDependencyRows(options?: {
  refresh?: boolean | undefined;
}): Promise<DependencyRow[]> {
  if (options?.refresh) {
    registryCache.clear();
  }
  const declarations = listDeclarations();

  // Warm cache once per unique (ecosystem, dependency) pair.
  const samples = new Map<
    string,
    {
      ecosystem: Ecosystem;
      dependency: string;
      declared: string;
      resolved: string | null;
    }
  >();
  for (const item of declarations) {
    const key = `${item.ecosystem}::${item.dependency}`;
    if (!samples.has(key) && !item.local) {
      samples.set(key, {
        ecosystem: item.ecosystem,
        dependency: item.dependency,
        declared: item.declared,
        resolved: item.resolved,
      });
    }
  }
  await Promise.all(
    [...samples.values()].map(async (sample) => {
      await fetchRegistry(
        sample.ecosystem,
        sample.dependency,
        sample.declared,
        sample.resolved,
      );
    }),
  );

  lastRegistryCheckAt = new Date().toISOString();

  const rows: DependencyRow[] = [];
  for (const item of declarations) {
    rows.push({
      ...item,
      registry: await fetchRegistry(
        item.ecosystem,
        item.dependency,
        item.declared,
        item.resolved,
      ),
    });
  }
  return rows;
}

function summarize(rows: DependencyRow[]) {
  const unique = new Set(
    rows.map((row) => `${row.ecosystem}::${row.dependency}`),
  );
  const ecosystems = [...new Set(rows.map((row) => row.ecosystem))].sort();
  const byDepClass = new Map<string, UpdateClass>();
  for (const row of rows) {
    const key = `${row.ecosystem}::${row.dependency}`;
    const prev = byDepClass.get(key);
    const rank: Record<UpdateClass, number> = {
      deprecated: 0,
      "major-available": 1,
      "minor-available": 2,
      "patch-available": 3,
      "registry-check-failed": 4,
      skipped: 5,
      "up-to-date": 6,
    };
    if (!prev || rank[row.registry.classification] < rank[prev]) {
      byDepClass.set(key, row.registry.classification);
    }
  }

  let upToDate = 0;
  let updatesAvailable = 0;
  let deprecated = 0;
  let failed = 0;
  for (const classification of byDepClass.values()) {
    if (classification === "up-to-date" || classification === "skipped") {
      upToDate += 1;
    } else if (classification === "deprecated") {
      deprecated += 1;
      updatesAvailable += 1;
    } else if (classification === "registry-check-failed") {
      failed += 1;
    } else {
      updatesAvailable += 1;
    }
  }

  return {
    total: unique.size,
    outdated: updatesAvailable,
    upToDate,
    errors: failed,
    uniqueDependencies: unique.size,
    declarationCount: rows.length,
    updatesAvailable,
    deprecated,
    registryFailures: failed,
    lastRegistryCheckAt,
    ecosystems: ecosystems.length > 0 ? ecosystems : ["node", "rust"],
  };
}

function validateUpdateRequest(input: unknown): UpdateRequest {
  if (!input || typeof input !== "object") {
    throw new Error("Invalid update payload");
  }
  const body = input as Record<string, unknown>;
  const manifestId = body["manifestId"];
  const dependency = body["dependency"];
  const depType = body["depType"];
  const targetVersion = body["targetVersion"];

  if (typeof manifestId !== "string" || !manifestId) {
    throw new Error("manifestId is required");
  }
  if (typeof dependency !== "string" || !dependency) {
    throw new Error("dependency is required");
  }
  if (!ALL_DEP_TYPES.includes(depType as DepType)) {
    throw new Error("depType is invalid");
  }
  if (typeof targetVersion !== "string" || !targetVersion.trim()) {
    throw new Error("targetVersion is required");
  }
  if (
    targetVersion.includes("..") ||
    targetVersion.includes("/") ||
    /\s/.test(targetVersion)
  ) {
    throw new Error("targetVersion looks unsafe");
  }

  assertApprovedManifest(manifestId);

  return {
    manifestId,
    dependency,
    depType: depType as DepType,
    targetVersion: targetVersion.trim().replace(/^[~^]/, ""),
    preserveRange: body["preserveRange"] !== false,
  };
}

function replaceCargoVersion(
  original: string,
  sectionName: CargoDepType,
  dependency: string,
  nextVersion: string,
): { updated: string; from: string; to: string } {
  const lines = original.split("\n");
  let currentSection: string | null = null;
  let foundFrom: string | null = null;
  const escaped = dependency.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const simpleRe = new RegExp(`^(\\s*${escaped}\\s*=\\s*)"([^"]+)"(.*)$`);
  const tableStartRe = new RegExp(`^\\s*${escaped}\\s*=\\s*\\{`);

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i] ?? "";
    const stripped = line.replace(/#.*$/, "").trim();
    const sectionMatch = /^\[([^\]]+)\]$/.exec(stripped);
    if (sectionMatch) {
      currentSection = sectionMatch[1]?.trim() ?? null;
      continue;
    }
    if (currentSection !== sectionName) continue;

    const simple = simpleRe.exec(line);
    if (simple?.[1] && simple[2] !== undefined) {
      foundFrom = simple[2];
      lines[i] = `${simple[1]}"${nextVersion}"${simple[3] ?? ""}`;
      break;
    }

    if (tableStartRe.test(line)) {
      let j = i;
      let depth =
        (line.match(/\{/g)?.length ?? 0) - (line.match(/\}/g)?.length ?? 0);
      while (j < lines.length) {
        const candidate = lines[j] ?? "";
        const verMatch = /(\bversion\s*=\s*)"([^"]+)"/.exec(candidate);
        if (verMatch?.[1] && verMatch[2] !== undefined) {
          foundFrom = verMatch[2];
          lines[j] = candidate.replace(
            /(\bversion\s*=\s*)"([^"]+)"/,
            `$1"${nextVersion}"`,
          );
          break;
        }
        if (depth <= 0) break;
        j += 1;
        const nextLine = lines[j] ?? "";
        depth +=
          (nextLine.match(/\{/g)?.length ?? 0) -
          (nextLine.match(/\}/g)?.length ?? 0);
      }
      if (foundFrom !== null) break;
    }
  }

  if (foundFrom === null) {
    throw new Error(
      `${dependency} not found with an editable version in [${sectionName}]`,
    );
  }

  return { updated: lines.join("\n"), from: foundFrom, to: nextVersion };
}

async function applyCargoUpdate(
  manifest: ManifestInfo,
  request: UpdateRequest,
  options: { dryRun: boolean },
): Promise<{
  dryRun: boolean;
  from: string;
  to: string;
  lockfileSynced: boolean;
}> {
  if (!CARGO_DEP_TYPES.includes(request.depType as CargoDepType)) {
    throw new Error(`Invalid Cargo dependency section: ${request.depType}`);
  }
  const exactParsed = parseExactSemVer(request.targetVersion);
  if (!exactParsed) {
    throw new Error(`Invalid target version: ${request.targetVersion}`);
  }

  const original = await fsp.readFile(manifest.absolutePackageJson, "utf8");
  const { updated, from, to } = replaceCargoVersion(
    original,
    request.depType as CargoDepType,
    request.dependency,
    exactParsed.raw,
  );

  if (options.dryRun) {
    return { dryRun: true, from, to, lockfileSynced: false };
  }

  if (from === to) {
    return { dryRun: false, from, to, lockfileSynced: false };
  }

  await fsp.writeFile(manifest.absolutePackageJson, updated, "utf8");

  try {
    await execFileAsync("cargo", ["update", "--workspace"], {
      cwd: ROOT,
      timeout: 120_000,
      maxBuffer: 10 * 1024 * 1024,
    });
    return { dryRun: false, from, to, lockfileSynced: true };
  } catch (error) {
    await fsp.writeFile(manifest.absolutePackageJson, original, "utf8");
    throw new Error(
      `Cargo lockfile update failed; restored ${manifest.relativePackageJson}. ${
        error instanceof Error ? error.message : String(error)
      }`,
    );
  }
}

async function applyUpdate(
  request: UpdateRequest,
  options: { dryRun: boolean },
): Promise<{
  dryRun: boolean;
  from: string;
  to: string;
  lockfileSynced: boolean;
}> {
  const manifest = assertApprovedManifest(request.manifestId);
  if (manifest.ecosystem === "rust") {
    return applyCargoUpdate(manifest, request, options);
  }

  const original = await fsp.readFile(manifest.absolutePackageJson, "utf8");
  const json = JSON.parse(original) as Record<
    string,
    Record<string, string> | undefined
  >;
  const block = json[request.depType];
  if (!block || !(request.dependency in block)) {
    throw new Error(
      `${request.dependency} not found in ${request.depType} of ${manifest.id}`,
    );
  }

  const from = block[request.dependency] ?? "";
  const exactParsed = parseExactSemVer(request.targetVersion);
  if (!exactParsed) {
    throw new Error(`Invalid target version: ${request.targetVersion}`);
  }
  const exact = exactParsed.raw;
  const to = request.preserveRange ? preserveRange(from, exact) : exact;

  if (options.dryRun) {
    return { dryRun: true, from, to, lockfileSynced: false };
  }

  if (from === to) {
    return { dryRun: false, from, to, lockfileSynced: false };
  }

  block[request.dependency] = to;
  await fsp.writeFile(
    manifest.absolutePackageJson,
    `${JSON.stringify(json, null, 2)}\n`,
    "utf8",
  );

  try {
    // Refresh the lockfile from manifests without running prepare/build hooks.
    await execFileAsync(
      "pnpm",
      ["install", "--lockfile-only", "--ignore-scripts"],
      {
        cwd: ROOT,
        timeout: 120_000,
        maxBuffer: 10 * 1024 * 1024,
      },
    );
    return { dryRun: false, from, to, lockfileSynced: true };
  } catch (error) {
    await fsp.writeFile(manifest.absolutePackageJson, original, "utf8");
    throw new Error(
      `Package manager update failed; restored ${manifest.relativePackageJson}. ${
        error instanceof Error ? error.message : String(error)
      }`,
    );
  }
}

function assertMajorUpgradeAllowed(
  request: UpdateRequest,
  allowMajor: boolean,
): void {
  const current = listDeclarations().find(
    (row) =>
      row.manifestId === request.manifestId &&
      row.dependency === request.dependency &&
      row.depType === request.depType,
  );
  if (!current) {
    throw new Error(`Declaration not found for ${request.dependency}`);
  }
  const currentParsed = parseSemVer(
    effectiveBaseline(current.declared, current.resolved, current.ecosystem),
  );
  const targetParsed = parseExactSemVer(request.targetVersion);
  const isMajor =
    Boolean(currentParsed && targetParsed) &&
    ((targetParsed?.major ?? 0) > (currentParsed?.major ?? 0) ||
      (current.ecosystem === "rust" &&
        currentParsed?.major === 0 &&
        (targetParsed?.minor ?? 0) > (currentParsed?.minor ?? 0)));
  if (isMajor && !allowMajor) {
    throw new Error(
      `Refusing major upgrade for ${request.dependency} (${currentParsed?.raw ?? current.declared} → ${targetParsed?.raw ?? request.targetVersion}) without allowMajor`,
    );
  }
}

async function handleApi(
  req: IncomingMessage,
  res: ServerResponse,
  url: URL,
): Promise<void> {
  const method = req.method ?? "GET";
  const pathname = url.pathname;

  if (method === "POST" && !isAllowedMutationRequest(req)) {
    sendJson(res, 403, {
      error: "Cross-origin or non-JSON mutation request rejected",
    });
    return;
  }

  if (method === "GET" && pathname === "/api/packages") {
    const packages = discoverManifests().map((item) => ({
      id: item.id,
      name: item.name,
      label: item.label,
      ecosystem: item.ecosystem,
      relativePackageJson: item.relativePackageJson,
    }));
    sendJson(res, 200, { packages });
    return;
  }

  if (method === "GET" && pathname === "/api/dependencies") {
    const refresh = url.searchParams.get("refresh") === "1";
    const rows = await buildDependencyRows({ refresh });
    sendJson(res, 200, {
      dependencies: rows,
      summary: summarize(rows),
      lastRegistryCheckAt,
    });
    return;
  }

  if (method === "GET" && pathname === "/api/summary") {
    const rows = await buildDependencyRows();
    sendJson(res, 200, summarize(rows));
    return;
  }

  if (method === "POST" && pathname === "/api/refresh") {
    registryCache.clear();
    const rows = await buildDependencyRows({ refresh: true });
    sendJson(res, 200, {
      dependencies: rows,
      summary: summarize(rows),
      lastRegistryCheckAt,
    });
    return;
  }

  if (method === "GET" && pathname === "/api/versions") {
    const name = url.searchParams.get("name");
    if (!name) {
      sendJson(res, 400, { error: "name query param is required" });
      return;
    }
    const ecosystemParam = url.searchParams.get("ecosystem");
    const match = listDeclarations().find(
      (item) =>
        item.dependency === name &&
        (!ecosystemParam || item.ecosystem === ecosystemParam),
    );
    const ecosystem: Ecosystem =
      ecosystemParam === "rust"
        ? "rust"
        : ecosystemParam === "node"
          ? "node"
          : (match?.ecosystem ?? "node");
    const info = await fetchRegistry(
      ecosystem,
      name,
      match?.declared ?? "0.0.0",
      match?.resolved ?? null,
    );
    sendJson(res, 200, { dependency: name, ecosystem, ...info });
    return;
  }

  if (method === "POST" && pathname === "/api/update") {
    const body = (await readJsonBody(req)) as {
      dryRun?: boolean;
      allowMajor?: boolean;
    };
    const dryRun =
      Boolean(body.dryRun) || url.searchParams.get("dryRun") === "1";
    const request = validateUpdateRequest(body);
    assertMajorUpgradeAllowed(request, body.allowMajor === true);
    const result = await applyUpdate(request, { dryRun });
    sendJson(res, 200, { ok: true, ...request, ...result });
    return;
  }

  if (method === "POST" && pathname === "/api/update-bulk") {
    const body = (await readJsonBody(req)) as {
      dryRun?: boolean;
      updates?: unknown[];
    };
    const dryRun = Boolean(body.dryRun);
    if (!Array.isArray(body.updates) || body.updates.length === 0) {
      sendJson(res, 400, { error: "updates array is required" });
      return;
    }

    const results = [];
    for (const item of body.updates) {
      const request = validateUpdateRequest(item);
      assertMajorUpgradeAllowed(
        request,
        (item as { allowMajor?: boolean }).allowMajor === true,
      );
      results.push({
        ...request,
        ...(await applyUpdate(request, { dryRun })),
      });
    }

    sendJson(res, 200, { ok: true, dryRun, results });
    return;
  }

  sendJson(res, 404, { error: `Unknown API route: ${pathname}` });
}

export async function requestListener(
  req: IncomingMessage,
  res: ServerResponse,
): Promise<void> {
  try {
    if (!isLocalHost(req)) {
      sendJson(res, 403, { error: "Host not allowed" });
      return;
    }

    const url = new URL(req.url ?? "/", `http://${HOST}`);

    if (
      (req.method ?? "GET") === "GET" &&
      (url.pathname === "/" || url.pathname === "/index.html")
    ) {
      const html = await fsp.readFile(INDEX_HTML, "utf8");
      sendText(res, 200, html, "text/html; charset=utf-8");
      return;
    }

    if (url.pathname.startsWith("/api/")) {
      await handleApi(req, res, url);
      return;
    }

    sendJson(res, 404, { error: "Not found" });
  } catch (error) {
    sendJson(res, 500, {
      error: error instanceof Error ? error.message : String(error),
    });
  }
}

function listen(port: number): void {
  const server = createServer((req, res) => {
    void requestListener(req, res);
  });

  server.on("error", (error: NodeJS.ErrnoException) => {
    if (error.code === "EADDRINUSE" && port < PREFERRED_PORT + 20) {
      listen(port + 1);
      return;
    }
    console.error(error);
    process.exit(1);
  });

  server.listen(port, HOST, () => {
    console.log(
      `[monitor] Zealakit PDF Dependency Monitor → http://${HOST}:${port}`,
    );
    console.log(
      "[monitor] Scope: root + packages/* + Cargo.toml + crates/* (examples/ excluded)",
    );
  });
}

if (
  process.argv[1] &&
  path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  listen(PREFERRED_PORT);
}
