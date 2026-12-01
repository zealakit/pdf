import { describe, test } from "node:test";
import { createApp, h } from "vue";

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
});
