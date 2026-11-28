import assert from "node:assert/strict";

export type PdfMountedAdapter = {
  readonly root: HTMLElement;
  readonly unmount: () => void;
};

export type PdfAdapterDriver = {
  readonly name: string;
  readonly mountPdf: (options?: {
    readonly pageCount?: number | undefined;
    readonly dir?: "ltr" | "rtl" | undefined;
  }) => Promise<PdfMountedAdapter>;
};

export async function runPdfConformanceSuite(
  driver: PdfAdapterDriver,
): Promise<void> {
  const mounted = await driver.mountPdf({ pageCount: 4, dir: "ltr" });
  try {
    const { root } = mounted;
    assert.equal(root.getAttribute("data-slot"), "pdf-root");
    assert.equal(root.getAttribute("role"), "region");
    assert.ok(
      root.querySelector('[data-slot="pdf-viewport"]') !== null,
      "Missing pdf-viewport",
    );
    assert.ok(
      root.querySelector('[data-slot="pdf-page"]') !== null,
      "Missing pdf-page",
    );
    assert.ok(
      root.querySelector('[data-slot="pdf-toolbar"]') !== null,
      "Missing pdf-toolbar",
    );

    const beforePage = Number(root.getAttribute("data-current-page") ?? "0");
    root.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    );
    await new Promise((r) => setTimeout(r, 0));
    const afterPage = Number(root.getAttribute("data-current-page") ?? "0");
    assert.equal(afterPage, beforePage + 1);
  } finally {
    mounted.unmount();
  }
}
