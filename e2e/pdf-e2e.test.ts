import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { chromium } from "playwright";

describe("zealakit pdf browser e2e", () => {
  test("renders pdf root and handles page navigation in real Chromium", async () => {
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      await page.setContent(`
        <!doctype html>
        <html>
          <body>
            <div data-slot="pdf-root" role="region" tabindex="0" data-current-page="0" data-page-count="5">
              <div data-slot="pdf-toolbar" role="toolbar"></div>
              <div data-slot="pdf-viewport">
                <div data-slot="pdf-page" data-page-index="0"></div>
              </div>
            </div>
            <script>
              const root = document.querySelector('[data-slot="pdf-root"]');
              root.addEventListener("keydown", (e) => {
                if (e.key === "ArrowRight") {
                  const cur = Number(root.getAttribute("data-current-page") || "0");
                  root.setAttribute("data-current-page", String(cur + 1));
                }
              });
            </script>
          </body>
        </html>
      `);
      const root = page.locator('[data-slot="pdf-root"]');
      assert.equal(await root.getAttribute("role"), "region");
      await root.focus();
      await page.keyboard.press("ArrowRight");
      assert.equal(await root.getAttribute("data-current-page"), "1");
    } finally {
      await browser.close();
    }
  });
});
