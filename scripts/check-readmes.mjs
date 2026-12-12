#!/usr/bin/env node
// Verifies the 9-locale README & localized docs system.
import { existsSync, lstatSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const base = "https://github.com/zealakit/pdf/blob/main";
const locales = [
  "en-US",
  "vi-VN",
  "zh-CN",
  "ru-RU",
  "es-ES",
  "ja-JP",
  "lo-LA",
  "fr-FR",
  "de-DE",
];
const packages = [
  "pdf",
  "pdf-vanilla",
  "pdf-react",
  "pdf-vue",
  "pdf-svelte",
].map((dir) => ({
  dir,
  name: JSON.parse(
    readFileSync(path.join(root, "packages", dir, "package.json"), "utf8"),
  ).name,
}));

const errors = [];
const fail = (message) => errors.push(message);

const strip = (text) =>
  text.replace(/```[\s\S]*?```/g, (block) => block.replace(/[^\n]/g, ""));

const headings = (text) =>
  [...text.matchAll(/^(#{1,6}) (.+)$/gm)].map(
    (match) => `${match[1]} ${match[2]}`,
  );

const codeBlocks = (text) =>
  [...text.matchAll(/```(\w*)\n([\s\S]*?)```/g)].map((m) => m[0]);

const tableShapes = (text) =>
  strip(text)
    .split("\n")
    .filter((line) => line.startsWith("|"))
    .map((line) => (line.match(/(?<!\\)\|/g) ?? []).length);

const FIXED_CELL = /^[\s\p{N}\p{P}]*$/u;
const codeSpans = (text) =>
  [...text.matchAll(/`([^`]*)`/g)].map((match) => match[1]);

const tableCells = (text) =>
  strip(text)
    .split("\n")
    .filter((line) => line.startsWith("|"))
    .map((line) => {
      const cells = line
        .split(/(?<!\\)\|/)
        .slice(1, -1)
        .map((cell) => cell.trim());
      return cells.map((cell) => {
        const spans = codeSpans(cell).sort();
        const rest = cell.replace(/`[^`]*`/g, "");
        return FIXED_CELL.test(rest) ? { fixed: cell } : { spans };
      });
    });

const BLOCK_START =
  /^(#{1,6}\s|>|\s*[-*+]\s|\s*\d+\.\s|\||---|\*\*\*|___|!\[|<)/;

function findWrappedParagraphLines(text) {
  const lines = strip(text).split("\n");
  const wrapped = [];
  for (let i = 1; i < lines.length; i += 1) {
    const prev = lines[i - 1].trim();
    const curr = lines[i].trim();
    if (!prev || !curr) continue;
    if (BLOCK_START.test(prev) || BLOCK_START.test(curr)) continue;
    wrapped.push(i + 1);
  }
  return wrapped;
}

function checkCommon(file, text, expectedH1, { requireNote = true } = {}) {
  const prose = strip(text);
  if (!text.startsWith(`# ${expectedH1}\n`)) {
    fail(`${file}: H1 must be "# ${expectedH1}"`);
  }
  if (text.includes(".agents/skills")) {
    fail(`${file}: forbidden .agents/skills link`);
  }
  if (/\]\((?!https?:\/\/|#|mailto:)/.test(prose)) {
    fail(`${file}: relative link found`);
  }
  if (/!\[[^\]]*\]\((?!https?:\/\/)/.test(prose)) {
    fail(`${file}: image must use an absolute URL`);
  }
  if (
    /\]\(https:\/\/github\.com\/zealakit\/pdf\/blob\/main[^)]*\.(png|jpe?g|gif|svg)(?!\?raw=true)/.test(
      prose,
    )
  ) {
    fail(`${file}: image URL must end with ?raw=true`);
  }
  if (requireNote && !prose.includes("> **Note**")) {
    fail(`${file}: missing > **Note**`);
  }
  if (/\bTODO\b/.test(prose)) {
    fail(`${file}: contains TODO`);
  }
  const wrapped = findWrappedParagraphLines(text);
  if (wrapped.length > 0) {
    fail(`${file}: wrapped paragraph at line(s) ${wrapped.join(", ")}`);
  }
}

function checkTranslatedGroup(files, sourceFile, expectedH1) {
  const texts = {};
  for (const file of files) {
    const absPath = path.join(root, file);
    if (!existsSync(absPath)) {
      fail(`${file} is missing`);
      continue;
    }
    texts[file] = readFileSync(absPath, "utf8");
  }

  const source = texts[sourceFile];
  if (!source) return;

  for (const file of files) {
    const text = texts[file];
    if (!text) continue;
    const prose = strip(text);
    checkCommon(file, text, expectedH1, { requireNote: true });

    for (const target of files) {
      if (!text.includes(`](${base}/${target})`)) {
        fail(`${file}: language switcher misses ${target}`);
      }
    }

    if (file === sourceFile) continue;

    const same = (label, left, right) => {
      if (JSON.stringify(left) !== JSON.stringify(right)) {
        fail(`${file}: ${label} differ from ${sourceFile}`);
      }
    };
    same("headings", headings(strip(source)), headings(prose));
    same("code blocks", codeBlocks(source), codeBlocks(text));
    same("table shapes", tableShapes(source), tableShapes(prose));

    const sourceRows = tableCells(source);
    const rows = tableCells(text);
    for (const [index, sourceRow] of sourceRows.entries()) {
      const row = rows[index];
      if (!row) continue;
      for (const [cellIndex, sourceCell] of sourceRow.entries()) {
        const cell = row[cellIndex];
        if (!cell) continue;
        if (JSON.stringify(sourceCell) !== JSON.stringify(cell)) {
          fail(
            `${file}: table row ${index + 1} cell ${cellIndex + 1} differs from ${sourceFile}`,
          );
        }
      }
    }
  }
}

function checkSingleLineSwitcher(file, text, targets) {
  const line = text
    .split("\n")
    .find((candidate) =>
      targets.every((target) => candidate.includes(`](${base}/${target})`)),
    );
  if (!line) {
    fail(`${file}: language links must be on a single line`);
    return;
  }
  const expectedSeparatorCount = targets.length - 1;
  const actualSeparatorCount = (line.match(/ · /g) ?? []).length;
  if (actualSeparatorCount < expectedSeparatorCount) {
    fail(`${file}: language links on switcher line must be separated by " · "`);
  }
}

// 1. Legacy README_VI.md / README_CN.md must not exist
for (const legacy of [
  "README_VI.md",
  "README_CN.md",
  ...packages.flatMap(({ dir }) => [
    `packages/${dir}/README_VI.md`,
    `packages/${dir}/README_CN.md`,
  ]),
]) {
  if (existsSync(path.join(root, legacy))) {
    fail(`${legacy}: legacy README must be removed`);
  }
}

// 2. Root README.md regular file (no docs/README.md)
const rootOverviewFiles = locales.map(
  (locale) => `docs/overview/overview.${locale}.md`,
);
const allPackageOverviewFiles = packages.flatMap(({ dir }) =>
  locales.map((locale) => `docs/packages/${dir}/overview.${locale}.md`),
);

const rootReadme = path.join(root, "README.md");
if (!existsSync(rootReadme)) {
  fail("README.md is missing");
} else {
  const stat = lstatSync(rootReadme);
  if (existsSync(path.join(root, "docs/README.md"))) {
    fail("docs/README.md must not exist (keep README.md at root only)");
  }
  if (stat.isSymbolicLink() || !stat.isFile()) {
    fail("README.md must be a regular file at root (not a symlink)");
  }
  const readmeText = readFileSync(rootReadme, "utf8");
  checkCommon("README.md", readmeText, "@zealakit/pdf", {
    requireNote: true,
  });
  const packageEnOverviewFiles = packages.map(
    ({ dir }) => `docs/packages/${dir}/overview.en-US.md`,
  );
  for (const file of [...rootOverviewFiles, ...packageEnOverviewFiles]) {
    if (!readmeText.includes(`](${base}/${file})`)) {
      fail(`README.md: missing link to ${file}`);
    }
  }
  checkSingleLineSwitcher("README.md", readmeText, rootOverviewFiles);
}

// 3. Root overview 9-locale parity
checkTranslatedGroup(
  rootOverviewFiles,
  "docs/overview/overview.en-US.md",
  "@zealakit/pdf",
);

// 4. Subpackage 9-locale overviews + real npm README cards
for (const { dir, name } of packages) {
  const pkgOverviewFiles = locales.map(
    (locale) => `docs/packages/${dir}/overview.${locale}.md`,
  );
  checkTranslatedGroup(
    pkgOverviewFiles,
    `docs/packages/${dir}/overview.en-US.md`,
    name,
  );

  const cardRel = `packages/${dir}/README.md`;
  const cardAbs = path.join(root, cardRel);
  if (!existsSync(cardAbs)) {
    fail(`${cardRel} is missing`);
  } else {
    if (lstatSync(cardAbs).isSymbolicLink()) {
      fail(`${cardRel}: must be a real file, not a symlink`);
    }
    const cardText = readFileSync(cardAbs, "utf8");
    checkCommon(cardRel, cardText, name, { requireNote: true });
    for (const file of pkgOverviewFiles) {
      if (!cardText.includes(`](${base}/${file})`)) {
        fail(`${cardRel}: missing link to ${file}`);
      }
    }
    checkSingleLineSwitcher(cardRel, cardText, pkgOverviewFiles);
  }
}

if (errors.length > 0) {
  console.error(errors.join("\n"));
  process.exit(1);
}
console.log(
  `check-readmes: verified ${rootOverviewFiles.length} root overviews, ${allPackageOverviewFiles.length} package overviews, ${packages.length} npm cards, and root README.md.`,
);
