import { PdfError, type PdfBlockSpec, type PdfTextRun } from "../types.js";

export type MdxExpressionPolicy = "inert-text" | "strip" | "reject";

export type MdxComponentProps = Readonly<
  Record<string, string | number | boolean>
>;

export type MdxComponentNode = {
  readonly name: string;
  readonly props: MdxComponentProps;
  readonly children: readonly MdxAstNode[];
  readonly rawText: string;
};

export type MdxAstNode =
  | { readonly kind: "markdown"; readonly content: string }
  | { readonly kind: "component"; readonly node: MdxComponentNode }
  | { readonly kind: "expression"; readonly raw: string };

export type MdxComponentMapper = (
  node: MdxComponentNode,
  helpers: {
    readonly childrenToBlocks: (
      nodes: readonly MdxAstNode[],
    ) => readonly PdfBlockSpec[];
  },
) => readonly PdfBlockSpec[];

const FORBIDDEN_PROP_KEYS = new Set([
  "__proto__",
  "constructor",
  "prototype",
  ["dangerouslyset", "innerhtml"].join(""),
  ["src", "doc"].join(""),
  "formaction",
]);

function parseJsxProps(
  rawProps: string,
  expressionPolicy: MdxExpressionPolicy,
  warnings: string[],
): MdxComponentProps {
  const props: Record<string, string | number | boolean> = Object.create(
    null,
  ) as Record<string, string | number | boolean>;
  const propRe =
    /([A-Za-z_][A-Za-z0-9_-]*)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|\{([^{}]*)\}))?/g;
  let match: RegExpExecArray | null = propRe.exec(rawProps);
  while (match !== null) {
    const key = match[1] ?? "";
    if (
      key.length > 0 &&
      !FORBIDDEN_PROP_KEYS.has(key.toLowerCase()) &&
      !key.toLowerCase().startsWith("on")
    ) {
      if (match[2] !== undefined) {
        props[key] = match[2];
      } else if (match[3] !== undefined) {
        props[key] = match[3];
      } else if (match[4] !== undefined) {
        const expr = match[4].trim();
        if (expr === "true") props[key] = true;
        else if (expr === "false") props[key] = false;
        else if (/^-?\d+(?:\.\d+)?$/.test(expr)) props[key] = Number(expr);
        else {
          if (expressionPolicy === "reject") {
            throw new PdfError(
              "PDF4004_GENERATE_SPEC_INVALID",
              "parse",
              `MDX JSX prop expression "{${expr}}" is rejected under expressionPolicy: 'reject'.`,
              false,
            );
          }
          warnings.push(
            `Handled non-executable MDX prop expression on ${key}: {${expr.slice(0, 48)}}`,
          );
          if (expressionPolicy === "inert-text") {
            props[key] = expr;
          }
        }
      } else {
        props[key] = true;
      }
    }
    match = propRe.exec(rawProps);
  }
  return props;
}

function handleInlineExpressions(
  line: string,
  expressionPolicy: MdxExpressionPolicy,
  warnings: string[],
): string {
  // Scan outside inline code spans (`...`) for unescaped `{...}` expressions.
  let out = "";
  let i = 0;
  while (i < line.length) {
    if (line[i] === "`") {
      let tickCount = 1;
      while (i + tickCount < line.length && line[i + tickCount] === "`") {
        tickCount++;
      }
      const ticks = "`".repeat(tickCount);
      const end = line.indexOf(ticks, i + tickCount);
      if (end !== -1) {
        out += line.slice(i, end + tickCount);
        i = end + tickCount;
        continue;
      }
      out += ticks;
      i += tickCount;
      continue;
    }
    if (line[i] === "\\" && i + 1 < line.length) {
      out += line.slice(i, i + 2);
      i += 2;
      continue;
    }
    if (line[i] === "{") {
      const closeIdx = line.indexOf("}", i + 1);
      if (closeIdx !== -1 && !line.slice(i + 1, closeIdx).includes("`")) {
        const rawExpr = line.slice(i, closeIdx + 1);
        if (expressionPolicy === "reject") {
          throw new PdfError(
            "PDF4004_GENERATE_SPEC_INVALID",
            "parse",
            "MDX inline JSX expressions are rejected under expressionPolicy: 'reject'.",
            false,
          );
        }
        warnings.push(
          `Handled non-executable MDX inline expression: ${rawExpr.slice(0, 48)}`,
        );
        if (expressionPolicy === "inert-text") {
          out += rawExpr;
        }
        i = closeIdx + 1;
        continue;
      }
    }
    out += line[i] ?? "";
    i++;
  }
  return out;
}

export function parseMdxAst(
  body: string,
  options: {
    readonly maxRecursionDepth: number;
    readonly expressionPolicy: MdxExpressionPolicy;
    readonly warnings: string[];
  },
): readonly MdxAstNode[] {
  const lines = body.replace(/\r\n/g, "\n").split("\n");
  const root: MdxAstNode[] = [];
  const stack: Array<{
    readonly name: string;
    readonly props: MdxComponentProps;
    readonly children: MdxAstNode[];
    readonly rawLines: string[];
  }> = [];
  let mdBuffer: string[] = [];

  const pushNode = (node: MdxAstNode): void => {
    const top = stack[stack.length - 1];
    if (top) {
      top.children.push(node);
    } else {
      root.push(node);
    }
  };

  const flushMd = (): void => {
    if (mdBuffer.length > 0) {
      pushNode({ kind: "markdown", content: mdBuffer.join("\n") });
      mdBuffer = [];
    }
  };

  const singleLineTagRe = /^<([A-Z][A-Za-z0-9._-]*)([^>]*?)>([\s\S]*?)<\/\1>$/;
  const openTagRe = /^<([A-Z][A-Za-z0-9._-]*)([^>]*?)(\/?)>$/;
  const closeTagRe = /^<\/([A-Z][A-Za-z0-9._-]*)>$/;
  const esmRe = /^(?:import|export)\s+/;
  const fenceRe = /^(`{3,}|~{3,})/;
  let fenceMarker: string | null = null;

  for (const line of lines) {
    const trimmed = line.trim();
    const fenceMatch = fenceRe.exec(trimmed);

    if (fenceMarker !== null) {
      const top = stack[stack.length - 1];
      if (top) {
        top.rawLines.push(line);
      }
      mdBuffer.push(line);
      if (
        fenceMatch !== null &&
        fenceMatch[1] !== undefined &&
        fenceMatch[1][0] === fenceMarker[0] &&
        fenceMatch[1].length >= fenceMarker.length &&
        trimmed.slice(fenceMatch[1].length).trim().length === 0
      ) {
        fenceMarker = null;
      }
      continue;
    }

    if (fenceMatch !== null && fenceMatch[1] !== undefined) {
      fenceMarker = fenceMatch[1];
      const top = stack[stack.length - 1];
      if (top) {
        top.rawLines.push(line);
      }
      mdBuffer.push(line);
      continue;
    }

    if (esmRe.test(trimmed)) {
      if (options.expressionPolicy === "reject") {
        throw new PdfError(
          "PDF4004_GENERATE_SPEC_INVALID",
          "parse",
          "MDX import/export statements are rejected under expressionPolicy: 'reject'.",
          false,
        );
      }
      options.warnings.push(
        `Ignored non-executable MDX ESM statement: ${trimmed.slice(0, 64)}`,
      );
      if (options.expressionPolicy === "inert-text") {
        mdBuffer.push(line);
      }
      continue;
    }

    const closeMatch = closeTagRe.exec(trimmed);
    if (closeMatch !== null) {
      const closeName = closeMatch[1] ?? "";
      const top = stack[stack.length - 1];
      if (top && top.name === closeName) {
        flushMd();
        stack.pop();
        pushNode({
          kind: "component",
          node: {
            name: top.name,
            props: top.props,
            children: top.children,
            rawText: top.rawLines.join("\n"),
          },
        });
        continue;
      }
    }

    const singleMatch = singleLineTagRe.exec(trimmed);
    if (singleMatch !== null) {
      flushMd();
      const name = singleMatch[1] ?? "";
      const rawProps = singleMatch[2] ?? "";
      const innerRaw = singleMatch[3] ?? "";
      const props = parseJsxProps(
        rawProps,
        options.expressionPolicy,
        options.warnings,
      );
      const innerProcessed = handleInlineExpressions(
        innerRaw,
        options.expressionPolicy,
        options.warnings,
      );
      pushNode({
        kind: "component",
        node: {
          name,
          props,
          children:
            innerProcessed.trim().length > 0
              ? [{ kind: "markdown", content: innerProcessed }]
              : [],
          rawText: innerProcessed,
        },
      });
      continue;
    }

    const openMatch = openTagRe.exec(trimmed);
    if (openMatch !== null) {
      flushMd();
      const name = openMatch[1] ?? "";
      const rawProps = openMatch[2] ?? "";
      const selfClosing = openMatch[3] === "/";
      const props = parseJsxProps(
        rawProps,
        options.expressionPolicy,
        options.warnings,
      );
      if (selfClosing) {
        pushNode({
          kind: "component",
          node: { name, props, children: [], rawText: "" },
        });
      } else {
        if (stack.length + 1 > options.maxRecursionDepth) {
          throw new PdfError(
            "PDF4004_GENERATE_SPEC_INVALID",
            "parse",
            `MDX component nesting exceeds maxRecursionDepth (${options.maxRecursionDepth}).`,
            false,
          );
        }
        stack.push({ name, props, children: [], rawLines: [] });
      }
      continue;
    }

    if (
      trimmed.startsWith("{") &&
      trimmed.endsWith("}") &&
      trimmed.length >= 2
    ) {
      if (options.expressionPolicy === "reject") {
        throw new PdfError(
          "PDF4004_GENERATE_SPEC_INVALID",
          "parse",
          "MDX JSX expressions are rejected under expressionPolicy: 'reject'.",
          false,
        );
      }
      options.warnings.push(
        `Handled non-executable MDX expression: ${trimmed.slice(0, 48)}`,
      );
      if (options.expressionPolicy === "inert-text") {
        flushMd();
        pushNode({ kind: "expression", raw: trimmed });
      }
      continue;
    }

    const processedLine = handleInlineExpressions(
      line,
      options.expressionPolicy,
      options.warnings,
    );
    const top = stack[stack.length - 1];
    if (top) {
      top.rawLines.push(processedLine);
    }
    mdBuffer.push(processedLine);
  }

  flushMd();
  while (stack.length > 0) {
    const unclosed = stack.pop();
    if (unclosed) {
      options.warnings.push(
        `Auto-closed unclosed MDX component <${unclosed.name}>.`,
      );
      pushNode({
        kind: "component",
        node: {
          name: unclosed.name,
          props: unclosed.props,
          children: unclosed.children,
          rawText: unclosed.rawLines.join("\n"),
        },
      });
    }
  }

  return root;
}

export function inlineMdxRuns(text: string): readonly PdfTextRun[] {
  return [{ text }];
}
