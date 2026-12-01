import { describe, test } from "node:test";
import { createRawSnippet, mount, unmount } from "svelte";

import {
  runPdfConformanceSuite,
  type PdfAdapterDriver,
} from "@zealakit/pdf-conformance";

import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "../dist/index.js";

const svelteDriver: PdfAdapterDriver = {
  name: "svelte",
  async mountPdf(opts) {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const comp = mount(PdfRoot, {
      target: host,
      props: {
        pageCount: opts?.pageCount ?? 4,
        dir: opts?.dir,
        children: createRawSnippet(() => ({
          render: () => `<div data-svelte-inner></div>`,
          setup: (innerTarget) => {
            const tbComp = mount(PdfToolbar, {
              target: innerTarget,
              props: {},
            });
            const vpComp = mount(PdfViewport, {
              target: innerTarget,
              props: {
                children: createRawSnippet(() => ({
                  render: () => `<div data-pages></div>`,
                  setup: (pTarget) => {
                    const pageComp = mount(PdfPage, {
                      target: pTarget,
                      props: { pageIndex: 0 },
                    });
                    return () => void unmount(pageComp);
                  },
                })),
              },
            });
            return () => {
              void unmount(vpComp);
              void unmount(tbComp);
            };
          },
        })),
      },
    });
    const mountedRoot = host.firstElementChild as HTMLElement;
    return {
      root: mountedRoot,
      unmount() {
        void unmount(comp);
        host.remove();
      },
    };
  },
};

describe("@zealakit/pdf-svelte conformance", () => {
  test("passes shared pdf conformance suite", async () => {
    await runPdfConformanceSuite(svelteDriver);
  });
});
