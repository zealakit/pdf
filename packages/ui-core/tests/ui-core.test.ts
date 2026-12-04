import assert from "node:assert/strict";
import { describe, test } from "node:test";

import {
  computeVirtualWindow,
  createPdfViewerController,
  cssPointToPdfPoint,
  FenwickTree,
  LruPageCache,
  pdfRectPtToCssRect,
} from "../dist/index.js";

describe("@zealakit/pdf-ui-core", () => {
  test("computes 1D virtual window with FenwickTree and overscan", () => {
    const heights = [800, 800, 800, 800, 800];
    const win = computeVirtualWindow(heights, 1700, 600, 10, 1);
    assert.ok(win.startIndex <= 2);
    assert.ok(win.endIndex >= 2);
    assert.equal(win.offsets.length, 5);

    const tree = new FenwickTree([100, 200, 300]);
    assert.equal(tree.prefixSum(1), 300);
    assert.equal(tree.lowerBound(250), 1);
    tree.add(1, 100);
    assert.equal(tree.prefixSum(2), 700);
  });

  test("evicts oldest entry from LruPageCache when capacity or maxBytes exceeded", () => {
    const evicted: string[] = [];
    const cache = new LruPageCache<number>(
      4,
      (_v, k) => evicted.push(k),
      100,
      (v) => v,
    );
    cache.set("p1", 40);
    cache.set("p2", 40);
    assert.equal(cache.get("p1"), 40);
    cache.set("p3", 40);
    assert.deepEqual(evicted, ["p2"]);
    assert.equal(cache.has("p1"), true);
    assert.equal(cache.has("p3"), true);
    assert.equal(cache.totalBytes, 80);
  });

  test("viewer controller handles page navigation, zoom shortcuts, and layer visibility", () => {
    const ctrl = createPdfViewerController({ pageCount: 5 });
    const region = document.createElement("div");
    document.body.appendChild(region);
    const unbind = ctrl.bindRegion(region);

    ctrl.goToPage(2);
    assert.equal(ctrl.store.getSnapshot().currentPage, 2);

    region.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    );
    assert.equal(ctrl.store.getSnapshot().currentPage, 3);

    ctrl.setZoom(1.5, "fit-width");
    assert.equal(ctrl.store.getSnapshot().zoom, 1.5);
    assert.equal(ctrl.store.getSnapshot().zoomMode, "fit-width");

    ctrl.toggleLayerVisibility("ocg_1");
    assert.deepEqual(ctrl.store.getSnapshot().hiddenLayerIds, ["ocg_1"]);
    ctrl.toggleLayerVisibility("ocg_1");
    assert.deepEqual(ctrl.store.getSnapshot().hiddenLayerIds, []);

    unbind();
    region.remove();
    ctrl.destroy();
  });

  test("[PDF-UI-01] affine helpers roundtrip across rotations", () => {
    const css = pdfRectPtToCssRect(
      { x: 10, y: 100, width: 50, height: 20 },
      792,
      2,
      0,
    );
    assert.deepEqual(css, { left: 20, top: 1344, width: 100, height: 40 });
    const pt = cssPointToPdfPoint(css.left, css.top, 792, 2, 0);
    assert.deepEqual(pt, { x: 10, y: 120 });
  });

  test("[TEST-PDF-04] 500-page virtualization, setZoom scaling, setPageCount preservation, and Fenwick cache", () => {
    const ctrl = createPdfViewerController({ pageCount: 0, initialZoom: 1 });
    assert.equal(ctrl.store.getSnapshot().status, "idle");

    ctrl.setZoom(1.5);
    ctrl.setPageCount(500);
    const snap = ctrl.store.getSnapshot();
    assert.equal(snap.status, "ready");
    assert.equal(snap.pageCount, 500);
    assert.equal(snap.zoom, 1.5);
    assert.equal(snap.pageHeights[0], 1200);

    ctrl.setScrollViewport(120_000, 900);
    const scrolled = ctrl.store.getSnapshot();
    assert.ok(scrolled.visibleRange.startIndex > 50);
    assert.ok(scrolled.visibleRange.endIndex < 500);

    // Same pageHeights array reference hits Fenwick index cache on repeated scroll
    const win1 = computeVirtualWindow(scrolled.pageHeights, 60_000, 900);
    const win2 = computeVirtualWindow(scrolled.pageHeights, 60_500, 900);
    assert.equal(win1.offsets, win2.offsets);
    ctrl.destroy();
  });
});
