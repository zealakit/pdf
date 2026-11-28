import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import { PdfDiffOverlay } from "../dist/diff.js";
import { PdfLayerList } from "../dist/layers.js";

describe("@zealakit/pdf-react Phase 5 ./diff & ./layers", () => {
  test("[PDF-UI-10][PDF-UI-11] renders PdfDiffOverlay and PdfLayerList with toggle callback", () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const toggled: string[] = [];

    flushSync(() => {
      root.render(
        createElement(
          "div",
          null,
          createElement(PdfDiffOverlay, {
            pageIndex: 0,
            scale: 1,
            changes: [
              {
                kind: "modified",
                pageIndexBase: 0,
                pageIndexRevised: 0,
                baseText: "100",
                revisedText: "200",
                baseRectsPt: [{ x: 10, y: 20, width: 30, height: 12 }],
                revisedRectsPt: [{ x: 10, y: 20, width: 30, height: 12 }],
              },
            ],
          }),
          createElement(PdfLayerList, {
            layers: [
              {
                id: "ocg_1_0",
                name: "Electrical",
                visible: true,
                intent: "View",
                pageIndices: [0],
                locked: false,
              },
            ],
            onToggleLayer: (id, nextVisible) => {
              toggled.push(`${id}:${nextVisible}`);
            },
          }),
        ),
      );
    });

    const diffEl = container.querySelector('[data-slot="pdf-diff-overlay"]');
    assert.ok(diffEl);
    assert.equal(diffEl.getAttribute("data-change-count"), "1");

    const layerBtn = container.querySelector<HTMLButtonElement>(
      '[data-slot="pdf-layer-item"]',
    );
    assert.ok(layerBtn);
    assert.equal(layerBtn.getAttribute("data-layer-id"), "ocg_1_0");
    assert.equal(layerBtn.getAttribute("data-layer-visible"), "true");
    layerBtn.click();
    assert.deepEqual(toggled, ["ocg_1_0:false"]);

    root.unmount();
    container.remove();
  });
});
