import "./styles.css";
import { createApp, h } from "vue";
import { PdfPage, PdfRoot, PdfToolbar, PdfViewport } from "@zealakit/pdf-vue";
import { PdfOutline } from "@zealakit/pdf-vue/outline";

const App = {
  render() {
    return h("main", [
      h("h1", "@zealakit/pdf — Vue 3 Headless Viewer"),
      h(
        PdfRoot,
        { pageCount: 3 },
        {
          default: () => [
            h(PdfToolbar, null, { default: () => "Toolbar" }),
            h(PdfOutline),
            h(PdfViewport, null, {
              default: () => [
                h(PdfPage, { pageIndex: 0 }, { default: () => "Page 1" }),
                h(PdfPage, { pageIndex: 1 }, { default: () => "Page 2" }),
              ],
            }),
          ],
        },
      ),
    ]);
  },
};

createApp(App).mount("#app");
