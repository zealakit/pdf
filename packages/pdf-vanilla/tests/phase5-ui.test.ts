import assert from "node:assert/strict";
import { describe, test } from "node:test";

import { createPdfViewer } from "../dist/index.js";
import { attachPdfDiff } from "../dist/diff.js";
import { attachPdfLayers } from "../dist/layers.js";

describe("@zealakit/pdf-vanilla Phase 5 ./diff & ./layers", () => {
  test("[PDF-UI-10][PDF-UI-11] attachPdfDiff & attachPdfLayers mount and clean up", () => {
    const diffHost = document.createElement("div");
    const detachDiff = attachPdfDiff(diffHost, {
      pageIndex: 0,
      changes: [
        {
          kind: "added",
          pageIndexBase: null,
          pageIndexRevised: 0,
          baseText: null,
          revisedText: "Added clause",
          baseRectsPt: [],
          revisedRectsPt: [{ x: 10, y: 20, width: 50, height: 12 }],
        },
      ],
    });
    assert.equal(diffHost.getAttribute("data-slot"), "pdf-diff-overlay");
    assert.equal(
      diffHost.querySelectorAll('[data-slot="pdf-diff-rect"]').length,
      1,
    );
    detachDiff();
    assert.equal(
      diffHost.querySelectorAll('[data-slot="pdf-diff-rect"]').length,
      0,
    );

    const layerHost = document.createElement("div");
    const toggled: string[] = [];
    const detachLayers = attachPdfLayers(layerHost, {
      layers: [
        {
          id: "ocg_2_0",
          name: "Dimensions",
          visible: false,
          intent: "View",
          pageIndices: [0],
          locked: false,
        },
      ],
      onToggleLayer: (id, next) => toggled.push(`${id}:${next}`),
    });
    const btn = layerHost.querySelector<HTMLButtonElement>(
      '[data-slot="pdf-layer-item"]',
    );
    assert.ok(btn);
    assert.equal(btn.getAttribute("data-visible"), "false");
    btn.click();
    assert.deepEqual(toggled, ["ocg_2_0:true"]);
    detachLayers();
  });

  test("[TEST-PDF-04] createPdfViewer attaches viewport scroll virtualization and data-active", () => {
    const root = document.createElement("div");
    const viewport = document.createElement("div");
    viewport.setAttribute("data-slot", "pdf-viewport");
    const page0 = document.createElement("div");
    page0.setAttribute("data-slot", "pdf-page");
    page0.setAttribute("data-page-index", "0");
    viewport.appendChild(page0);
    root.appendChild(viewport);

    const viewer = createPdfViewer(root, { pageCount: 0 });
    viewer.controller.setZoom(1.5);
    viewer.controller.setPageCount(500);
    assert.equal(viewer.controller.store.getSnapshot().pageCount, 500);
    assert.equal(viewer.controller.store.getSnapshot().zoom, 1.5);
    assert.equal(page0.getAttribute("data-active"), "true");

    Object.defineProperty(viewport, "scrollTop", {
      value: 15_000,
      configurable: true,
    });
    Object.defineProperty(viewport, "clientHeight", {
      value: 800,
      configurable: true,
    });
    viewport.dispatchEvent(new window.Event("scroll"));
    assert.equal(viewer.controller.store.getSnapshot().scrollTop, 15_000);
    viewer.destroy();
  });
});
