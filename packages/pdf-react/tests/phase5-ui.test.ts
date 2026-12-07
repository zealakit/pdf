import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createElement } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import { createPdfViewerController } from "@zealakit/pdf-ui-core/view";

import { PdfDiffOverlay } from "../dist/diff.js";
import { PdfLayerList } from "../dist/layers.js";
import { PdfPage, PdfRoot, PdfViewport } from "../dist/index.js";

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
    assert.equal(layerBtn.getAttribute("data-visible"), "true");
    layerBtn.click();
    assert.deepEqual(toggled, ["ocg_1_0:false"]);

    root.unmount();
    container.remove();
  });

  test("[TEST-PDF-04] stabilizes controller on 0->500 pageCount and avoids PdfPage re-renders on scroll", () => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    const root = createRoot(container);
    const controller = createPdfViewerController({
      pageCount: 0,
      initialZoom: 1,
    });
    let page0Renders = 0;

    function TrackedPage({ pageIndex }: { pageIndex: number }) {
      if (pageIndex === 0) page0Renders++;
      return createElement(PdfPage, { pageIndex });
    }

    flushSync(() => {
      root.render(
        createElement(
          PdfRoot,
          { controller, pageCount: 0 },
          createElement(
            PdfViewport,
            null,
            createElement(TrackedPage, { pageIndex: 0 }),
          ),
        ),
      );
    });
    assert.equal(page0Renders, 1);

    controller.setZoom(1.5);
    flushSync(() => {
      root.render(
        createElement(
          PdfRoot,
          { controller, pageCount: 500 },
          createElement(
            PdfViewport,
            null,
            createElement(TrackedPage, { pageIndex: 0 }),
          ),
        ),
      );
    });
    assert.equal(controller.store.getSnapshot().pageCount, 500);
    assert.equal(controller.store.getSnapshot().zoom, 1.5);

    const rendersBeforeScroll = page0Renders;
    const viewport = container.querySelector(
      '[data-slot="pdf-viewport"]',
    ) as HTMLElement;
    Object.defineProperty(viewport, "scrollTop", {
      value: 24_000,
      configurable: true,
    });
    Object.defineProperty(viewport, "clientHeight", {
      value: 800,
      configurable: true,
    });
    viewport.dispatchEvent(new window.Event("scroll", { bubbles: true }));
    assert.equal(controller.store.getSnapshot().scrollTop, 24_000);
    assert.equal(page0Renders, rendersBeforeScroll);

    root.unmount();
    controller.destroy();
    container.remove();
  });
});
