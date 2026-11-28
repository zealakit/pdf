import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import {
  runPdfConformanceSuite,
  type PdfAdapterDriver,
} from "@zealakit/pdf-conformance";
import { createPdfEditorExtensions } from "@zealakit/pdf-ui-core/extensions";

import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "../dist/index.js";
import { PdfOutline } from "../dist/outline.js";
import { PdfThumbnails } from "../dist/thumbnails.js";
import { PdfSearch } from "../dist/search.js";
import { PdfFormOverlay } from "../dist/forms.js";
import { PdfAnnotationLayer, PdfRedactionTool } from "../dist/annotate.js";
import { PdfSignaturePad } from "../dist/sign.js";

const reactDriver: PdfAdapterDriver = {
  name: "react",
  async mountPdf(opts) {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    flushSync(() => {
      root.render(
        createElement(
          PdfRoot,
          { pageCount: opts?.pageCount ?? 4, dir: opts?.dir },
          createElement(PdfToolbar, null),
          createElement(
            PdfViewport,
            null,
            createElement(PdfPage, { pageIndex: 0 }),
          ),
        ),
      );
    });
    await new Promise((r) => setTimeout(r, 0));
    const mountedRoot = container.firstElementChild as HTMLElement;
    return {
      root: mountedRoot,
      unmount() {
        flushSync(() => root.unmount());
        container.remove();
      },
    };
  },
};

describe("@zealakit/pdf-react conformance and 7 subpaths", () => {
  test("passes shared pdf conformance suite", async () => {
    await runPdfConformanceSuite(reactDriver);
  });

  test("exports all 7 subpath modules", () => {
    assert.equal(typeof PdfOutline, "function");
    assert.equal(typeof PdfThumbnails, "function");
    assert.equal(typeof PdfSearch, "function");
    assert.equal(typeof PdfFormOverlay, "function");
    assert.equal(typeof PdfAnnotationLayer, "function");
    assert.equal(typeof PdfRedactionTool, "function");
    assert.equal(typeof PdfSignaturePad, "function");
  });

  test("PdfRedactionTool toggles active state and editor extensions hydrate/delete/undo", () => {
    const ext = createPdfEditorExtensions();
    ext.hydrateAnnotations([
      {
        id: "ann-1",
        pageUid: "page-0",
        pageIndex: 0,
        kind: "note",
        pointPt: { x: 10, y: 20 },
        content: "Review note",
        color: "#22c55e",
      },
    ]);
    assert.equal(ext.store.getSnapshot().annotations.length, 1);
    ext.deleteAnnotation("ann-1");
    assert.equal(ext.store.getSnapshot().annotations.length, 0);
    ext.undo();
    assert.equal(ext.store.getSnapshot().annotations.length, 1);

    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    flushSync(() => {
      root.render(
        createElement(PdfRedactionTool, { extensions: ext }, "Redact"),
      );
    });
    const btn = container.querySelector(
      '[data-slot="pdf-redaction-tool"]',
    ) as HTMLButtonElement | null;
    assert.ok(btn);
    assert.equal(btn.getAttribute("data-state"), "idle");
    flushSync(() => {
      btn.click();
    });
    assert.equal(btn.getAttribute("data-state"), "active");
    flushSync(() => root.unmount());
    container.remove();
  });
});
