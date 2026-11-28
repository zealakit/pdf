import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import {
  runPdfConformanceSuite,
  type PdfAdapterDriver,
} from "@zealakit/pdf-conformance";

import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "../dist/index.js";
import { PdfOutline } from "../dist/outline.js";
import { PdfThumbnails } from "../dist/thumbnails.js";
import { PdfSearch } from "../dist/search.js";
import { PdfFormOverlay } from "../dist/forms.js";
import { PdfAnnotationLayer } from "../dist/annotate.js";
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
    assert.equal(typeof PdfSignaturePad, "function");
  });
});
