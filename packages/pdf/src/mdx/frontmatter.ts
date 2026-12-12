import { PdfError } from "../types.js";

export type MdxFrontmatter = Readonly<
  Record<string, string | readonly string[]>
>;

const MAX_FRONTMATTER_BYTES = 64 * 1024;
const MAX_FRONTMATTER_KEYS = 64;
const FORBIDDEN_KEYS = new Set(["__proto__", "constructor", "prototype"]);

function unquoteYaml(raw: string): string {
  const trimmed = raw.trim();
  if (
    (trimmed.startsWith('"') && trimmed.endsWith('"')) ||
    (trimmed.startsWith("'") && trimmed.endsWith("'"))
  ) {
    return trimmed.slice(1, -1);
  }
  return trimmed;
}

export function extractMdxFrontmatter(input: string): {
  readonly frontmatter: MdxFrontmatter;
  readonly body: string;
} {
  const normalized = input.replace(/\r\n/g, "\n");
  if (!normalized.startsWith("---\n")) {
    return {
      frontmatter: Object.create(null) as MdxFrontmatter,
      body: normalized,
    };
  }
  if (normalized.startsWith("---\n---\n")) {
    return {
      frontmatter: Object.create(null) as MdxFrontmatter,
      body: normalized.slice(8),
    };
  }
  if (normalized === "---\n---") {
    return {
      frontmatter: Object.create(null) as MdxFrontmatter,
      body: "",
    };
  }
  const endIdx = normalized.indexOf("\n---\n", 4);
  const eofEnd =
    endIdx === -1 && normalized.endsWith("\n---")
      ? normalized.length - 4
      : endIdx;
  if (eofEnd === -1) {
    return {
      frontmatter: Object.create(null) as MdxFrontmatter,
      body: normalized,
    };
  }

  const rawYaml = normalized.slice(4, eofEnd);
  if (rawYaml.length > MAX_FRONTMATTER_BYTES) {
    throw new PdfError(
      "PDF4004_GENERATE_SPEC_INVALID",
      "parse",
      `MDX frontmatter exceeds ${MAX_FRONTMATTER_BYTES} bytes.`,
      false,
    );
  }

  const record: Record<string, string | readonly string[]> = Object.create(
    null,
  ) as Record<string, string | readonly string[]>;
  const lines = rawYaml.split("\n");
  let activeArrayKey: string | null = null;
  let keyCount = 0;

  for (const line of lines) {
    const trimmed = line.trim();
    if (trimmed.length === 0 || trimmed.startsWith("#")) continue;

    if (trimmed.startsWith("- ") && activeArrayKey !== null) {
      const existing = record[activeArrayKey];
      if (Array.isArray(existing)) {
        (existing as string[]).push(unquoteYaml(trimmed.slice(2)));
      } else {
        record[activeArrayKey] = [unquoteYaml(trimmed.slice(2))];
      }
      continue;
    }

    activeArrayKey = null;
    const colonIdx = trimmed.indexOf(":");
    if (colonIdx <= 0) continue;

    const key = trimmed.slice(0, colonIdx).trim();
    if (FORBIDDEN_KEYS.has(key) || !/^[A-Za-z0-9_-]+$/.test(key)) continue;
    keyCount += 1;
    if (keyCount > MAX_FRONTMATTER_KEYS) {
      throw new PdfError(
        "PDF4004_GENERATE_SPEC_INVALID",
        "parse",
        `MDX frontmatter exceeds ${MAX_FRONTMATTER_KEYS} keys.`,
        false,
      );
    }

    const val = trimmed.slice(colonIdx + 1).trim();
    if (val.length === 0) {
      record[key] = [];
      activeArrayKey = key;
    } else if (val.startsWith("[") && val.endsWith("]")) {
      const items = val
        .slice(1, -1)
        .split(",")
        .map((part) => unquoteYaml(part))
        .filter((part) => part.length > 0);
      record[key] = items;
    } else {
      record[key] = unquoteYaml(val);
    }
  }

  const bodyStart = endIdx === -1 ? normalized.length : endIdx + 5;
  return {
    frontmatter: record,
    body: normalized.slice(bodyStart),
  };
}
