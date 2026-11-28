import { readFileSync } from "node:fs";
import { registerHooks } from "node:module";
import { fileURLToPath } from "node:url";
import { Window } from "happy-dom";
import { compile } from "svelte/compiler";

registerHooks({
  load(url, context, nextLoad) {
    if (url.endsWith(".svelte")) {
      const source = readFileSync(fileURLToPath(url), "utf8");
      const compiled = compile(source, {
        filename: fileURLToPath(url),
        generate: "client",
        css: "injected",
      });
      return { format: "module", source: compiled.js.code, shortCircuit: true };
    }
    return nextLoad(url, context);
  },
});

const win = new Window({ url: "https://localhost/" });
const g = globalThis as Record<string, unknown>;
g["window"] = win;
g["document"] = win.document;
g["HTMLElement"] = win.HTMLElement;
g["Element"] = win.Element;
g["Node"] = win.Node;
g["Comment"] = win.Comment;
g["Text"] = win.Text;
g["KeyboardEvent"] = win.KeyboardEvent;
g["PointerEvent"] = win.PointerEvent ?? win.MouseEvent;
g["customElements"] = win.customElements;
g["getComputedStyle"] = win.getComputedStyle.bind(win);
