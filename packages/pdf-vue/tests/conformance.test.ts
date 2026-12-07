import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createApp, h, ref } from "vue";
import { createPdfViewerController } from "@zealakit/pdf-ui-core/view";

import {
  runPdfConformanceSuite,
  type PdfAdapterDriver,
} from "@zealakit/pdf-conformance";

import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "../dist/index.js";

const vueDriver: PdfAdapterDriver = {
  name: "vue",
  async mountPdf(opts) {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const app = createApp({
      render() {
        return h(
          PdfRoot,
          { pageCount: opts?.pageCount ?? 4, dir: opts?.dir },
          {
            default: () => [
              h(PdfToolbar),
              h(PdfViewport, null, {
                default: () => h(PdfPage, { pageIndex: 0 }),
              }),
            ],
          },
        );
      },
    });
    app.mount(host);
    const mountedRoot = host.firstElementChild as HTMLElement;
    return {
      root: mountedRoot,
      unmount() {
        app.unmount();
        host.remove();
      },
    };
  },
};

describe("@zealakit/pdf-vue conformance", () => {
  test("passes shared pdf conformance suite", async () => {
    await runPdfConformanceSuite(vueDriver);
  });

  test("[TEST-PDF-04] supports 500-page scroll virtualization, dynamic pageCount, and data-active", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const controller = createPdfViewerController({ pageCount: 0 });
    const count = ref(0);
    const app = createApp({
      render() {
        return h(
          PdfRoot,
          { controller, pageCount: count.value },
          {
            default: () =>
              h(PdfViewport, null, {
                default: () => [
                  h(PdfPage, { pageIndex: 0 }),
                  h(PdfPage, { pageIndex: 1 }),
                ],
              }),
          },
        );
      },
    });
    app.mount(host);
    controller.setZoom(1.5);
    count.value = 500;
    await Promise.resolve();
    assert.equal(controller.store.getSnapshot().pageCount, 500);
    assert.equal(controller.store.getSnapshot().zoom, 1.5);

    const vp = host.querySelector('[data-slot="pdf-viewport"]') as HTMLElement;
    Object.defineProperty(vp, "scrollTop", {
      value: 12_000,
      configurable: true,
    });
    Object.defineProperty(vp, "clientHeight", {
      value: 800,
      configurable: true,
    });
    vp.dispatchEvent(new window.Event("scroll"));
    assert.equal(controller.store.getSnapshot().scrollTop, 12_000);

    const p0 = host.querySelector('[data-page-index="0"]');
    const p1 = host.querySelector('[data-page-index="1"]');
    assert.equal(p0?.getAttribute("data-active"), "true");
    assert.equal(p1?.getAttribute("data-active"), "false");

    app.unmount();
    controller.destroy();
    host.remove();
  });
});
