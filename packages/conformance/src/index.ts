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

const flushMicrotasks = (): Promise<void> =>
  new Promise((resolve) => setTimeout(resolve, 0));

export async function runPdfConformanceSuite(
  driver: PdfAdapterDriver,
): Promise<void> {
  const mounted = await driver.mountPdf({ pageCount: 4, dir: "ltr" });
  try {
    const { root } = mounted;
    assert.equal(
      root.getAttribute("data-slot"),
      "pdf-root",
      `${driver.name}: data-slot`,
    );
    assert.equal(root.getAttribute("role"), "region", `${driver.name}: role`);
    assert.equal(
      root.getAttribute("data-page-count"),
      "4",
      `${driver.name}: pageCount`,
    );
    assert.ok(
      root.querySelector('[data-slot="pdf-viewport"]') !== null,
      `${driver.name}: Missing pdf-viewport`,
    );
    assert.ok(
      root.querySelector('[data-slot="pdf-page"]') !== null,
      `${driver.name}: Missing pdf-page`,
    );
    assert.ok(
      root.querySelector('[data-slot="pdf-toolbar"]') !== null,
      `${driver.name}: Missing pdf-toolbar`,
    );

    const beforePage = Number(root.getAttribute("data-current-page") ?? "0");
    root.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }),
    );
    await flushMicrotasks();
    assert.equal(
      Number(root.getAttribute("data-current-page") ?? "0"),
      beforePage + 1,
      `${driver.name}: ArrowRight increments page`,
    );

    // IME composition must not trigger page navigation.
    root.dispatchEvent(
      new KeyboardEvent("keydown", {
        key: "ArrowRight",
        isComposing: true,
        bubbles: true,
      }),
    );
    await flushMicrotasks();
    assert.equal(
      Number(root.getAttribute("data-current-page") ?? "0"),
      beforePage + 1,
      `${driver.name}: IME composing ArrowRight ignored`,
    );

    // ArrowLeft returns to page 0 and clamps at 0.
    root.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }),
    );
    await flushMicrotasks();
    assert.equal(
      Number(root.getAttribute("data-current-page") ?? "0"),
      0,
      `${driver.name}: ArrowLeft decrements page`,
    );
    root.dispatchEvent(
      new KeyboardEvent("keydown", { key: "ArrowLeft", bubbles: true }),
    );
    await flushMicrotasks();
    assert.equal(
      Number(root.getAttribute("data-current-page") ?? "0"),
      0,
      `${driver.name}: ArrowLeft clamps at 0`,
    );
  } finally {
    mounted.unmount();
  }

  const rtl = await driver.mountPdf({ pageCount: 2, dir: "rtl" });
  try {
    assert.equal(
      rtl.root.getAttribute("dir"),
      "rtl",
      `${driver.name}: propagates dir="rtl"`,
    );
  } finally {
    rtl.unmount();
  }
}
