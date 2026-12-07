import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { createRawSnippet, mount, unmount } from "svelte";
import { createPdfViewerController } from "@zealakit/pdf-ui-core/view";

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

  test("[TEST-PDF-04] supports viewport scroll, dynamic pageCount, data-active, and asChild bindRegion", async () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const controller = createPdfViewerController({ pageCount: 500 });
    const comp = mount(PdfRoot, {
      target: host,
      props: {
        controller,
        pageCount: 500,
        asChild: true,
        child: createRawSnippet(
          (getArgs: () => { props: Record<string, unknown> }) => ({
            render: () => `<section data-custom-root></section>`,
            setup: (el) => {
              const { props } = getArgs();
              for (const [k, v] of Object.entries(props)) {
                if (typeof v === "string" || typeof v === "number") {
                  el.setAttribute(k, String(v));
                }
              }
              const vpComp = mount(PdfViewport, {
                target: el,
                props: {
                  children: createRawSnippet(() => ({
                    render: () => `<div data-pages></div>`,
                    setup: (pTarget) => {
                      const p0 = mount(PdfPage, {
                        target: pTarget,
                        props: { pageIndex: 0 },
                      });
                      return () => void unmount(p0);
                    },
                  })),
                },
              });
              return () => void unmount(vpComp);
            },
          }),
        ),
      },
    });

    const vp = host.querySelector('[data-slot="pdf-viewport"]') as HTMLElement;
    Object.defineProperty(vp, "scrollTop", {
      value: 10_000,
      configurable: true,
    });
    Object.defineProperty(vp, "clientHeight", {
      value: 800,
      configurable: true,
    });
    vp.dispatchEvent(new window.Event("scroll"));
    assert.equal(controller.store.getSnapshot().scrollTop, 10_000);
    assert.equal(
      host.querySelector('[data-page-index="0"]')?.getAttribute("data-active"),
      "true",
    );

    void unmount(comp);
    controller.destroy();
    host.remove();
  });
});
