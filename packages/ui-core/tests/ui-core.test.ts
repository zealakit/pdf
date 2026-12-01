import assert from "node:assert/strict";
import { describe, test } from "node:test";

import {
  computeVirtualWindow,
  createPdfEditorExtensions,
  createPdfViewerController,
  LruPageCache,
} from "../dist/index.js";

describe("@zealakit/pdf-ui-core", () => {
  test("computes 1D virtual window with overscan", () => {
    const heights = [800, 800, 800, 800, 800];
    const win = computeVirtualWindow(heights, 1700, 600, 10, 1);
    assert.ok(win.startIndex <= 2);
    assert.ok(win.endIndex >= 2);
    assert.equal(win.offsets.length, 5);
  });

  test("evicts oldest entry from LruPageCache when capacity exceeded", () => {
    const evicted: string[] = [];
    const cache = new LruPageCache<number>(2, (_v, k) => evicted.push(k));
    cache.set("p1", 1);
    cache.set("p2", 2);
    assert.equal(cache.get("p1"), 1);
    cache.set("p3", 3);
    assert.deepEqual(evicted, ["p2"]);
    assert.equal(cache.has("p1"), true);
    assert.equal(cache.has("p3"), true);
  });

  test("viewer controller handles page navigation and zoom shortcuts", () => {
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

    unbind();
    region.remove();
    ctrl.destroy();
  });

  test("editor extensions support undo/redo for form fields and signatures", () => {
    const ext = createPdfEditorExtensions();
    ext.setFormField("signer", "Alice");
    ext.addSignature({
      id: "sig-1",
      pageIndex: 0,
      x: 0.1,
      y: 0.1,
      width: 0.2,
      height: 0.1,
      label: "Alice",
    });
    assert.equal(ext.store.getSnapshot().canUndo, true);
    assert.equal(ext.store.getSnapshot().signatures.length, 1);

    ext.undo();
    assert.equal(ext.store.getSnapshot().signatures.length, 0);
    assert.equal(ext.store.getSnapshot().canRedo, true);

    ext.redo();
    assert.equal(ext.store.getSnapshot().signatures.length, 1);
  });
});
