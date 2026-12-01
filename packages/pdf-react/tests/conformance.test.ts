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
import { PdfSearchBar } from "../dist/search.js";
import { PdfFormLayer } from "../dist/forms.js";
import { PdfAnnotationLayer } from "../dist/annotate.js";
import { PdfSignatureLayer } from "../dist/sign.js";
import { PdfDiffOverlay } from "../dist/diff.js";
import { PdfLayerList } from "../dist/layers.js";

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

describe("@zealakit/pdf-react conformance and 9 subpaths", () => {
  test("passes shared pdf conformance suite", async () => {
    await runPdfConformanceSuite(reactDriver);
  });

  test("exports all 9 view-only subpath modules", () => {
    assert.equal(typeof PdfOutline, "function");
    assert.equal(typeof PdfThumbnails, "function");
    assert.equal(typeof PdfSearchBar, "function");
    assert.equal(typeof PdfFormLayer, "function");
    assert.equal(typeof PdfAnnotationLayer, "function");
    assert.equal(typeof PdfSignatureLayer, "function");
    assert.equal(typeof PdfDiffOverlay, "function");
    assert.equal(typeof PdfLayerList, "function");
  });

  test("[PDF-UI-12] view-only annotation/form/signature layers and diff/layers use affine + data-visible", () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    flushSync(() => {
      root.render(
        createElement(
          "div",
          null,
          createElement(PdfAnnotationLayer, { existingAnnotations: [] }),
          createElement(PdfFormLayer, { fields: [] }),
          createElement(PdfSignatureLayer, { signatures: [] }),
          createElement(PdfLayerList, {
            layers: [
              {
                id: "l1",
                name: "Layer 1",
                visible: true,
                intent: "View",
                pageIndices: [0],
                locked: false,
              },
            ],
          }),
          createElement(PdfDiffOverlay, {
            pageIndex: 0,
            pageHeightPt: 792,
            scale: 1,
            changes: [
              {
                kind: "added",
                pageIndexBase: null,
                pageIndexRevised: 0,
                baseText: null,
                revisedText: "Hello",
                baseRectsPt: [],
                revisedRectsPt: [{ x: 10, y: 100, width: 50, height: 20 }],
              },
            ],
          }),
        ),
      );
    });
    assert.ok(
      container.querySelector('[data-slot="pdf-annotation-layer"]') !== null,
    );
    assert.ok(container.querySelector('[data-slot="pdf-form-layer"]') !== null);
    assert.ok(
      container.querySelector('[data-slot="pdf-signature-layer"]') !== null,
    );

    const layerBtn = container.querySelector(
      '[data-slot="pdf-layer-item"]',
    ) as HTMLButtonElement | null;
    assert.equal(layerBtn?.getAttribute("data-visible"), "true");

    const diffRect = container.querySelector(
      '[data-slot="pdf-diff-rect"]',
    ) as HTMLElement | null;
    assert.equal(diffRect?.style.top, "672px");

    flushSync(() => root.unmount());
    container.remove();
  });
});
