import { describe, test } from "node:test";

import {
  runPdfConformanceSuite,
  type PdfAdapterDriver,
} from "@zealakit/pdf-conformance";

import { createPdfViewer } from "../dist/index.js";

const vanillaDriver: PdfAdapterDriver = {
  name: "vanilla",
  async mountPdf(opts) {
    const root = document.createElement("div");
    if (opts?.dir) root.setAttribute("dir", opts.dir);
    const toolbar = document.createElement("div");
    toolbar.setAttribute("data-slot", "pdf-toolbar");
    const viewport = document.createElement("div");
    viewport.setAttribute("data-slot", "pdf-viewport");
    const page = document.createElement("div");
    page.setAttribute("data-slot", "pdf-page");
    viewport.appendChild(page);
    root.appendChild(toolbar);
    root.appendChild(viewport);
    document.body.appendChild(root);

    const inst = createPdfViewer(root, { pageCount: opts?.pageCount ?? 4 });
    return {
      root,
      unmount() {
        inst.destroy();
        root.remove();
      },
    };
  },
};

describe("@zealakit/pdf-vanilla conformance", () => {
  test("passes shared pdf conformance suite", async () => {
    await runPdfConformanceSuite(vanillaDriver);
  });
});
