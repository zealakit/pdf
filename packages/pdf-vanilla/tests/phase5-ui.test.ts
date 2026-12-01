import assert from "node:assert/strict";
import { describe, test } from "node:test";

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
    assert.equal(btn.getAttribute("data-layer-visible"), "false");
    btn.click();
    assert.deepEqual(toggled, ["ocg_2_0:true"]);
    detachLayers();
  });
});
