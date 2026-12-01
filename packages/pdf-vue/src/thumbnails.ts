import { defineComponent, h, onBeforeUnmount, ref } from "vue";

import { usePdfVueCtx } from "./index.js";

export const PdfThumbnails = defineComponent({
  name: "PdfThumbnails",
  setup(_, { attrs, slots }) {
    const { controller } = usePdfVueCtx();
    const snap = ref(controller.store.getSnapshot());
    const unsub = controller.store.subscribe(() => {
      snap.value = controller.store.getSnapshot();
    });
    onBeforeUnmount(unsub);

    return () =>
      h(
        "aside",
        {
          ...attrs,
          "data-slot": "pdf-thumbnails",
          "data-page-count": snap.value.pageCount,
          "aria-label": "Page thumbnails",
        },
        slots.default
          ? slots.default({ pageCount: snap.value.pageCount })
          : Array.from({ length: snap.value.pageCount }, (_, idx) =>
              h(
                "button",
                {
                  key: idx,
                  type: "button",
                  "data-slot": "pdf-thumbnail",
                  "data-page-index": idx,
                  "aria-current":
                    snap.value.currentPage === idx ? "page" : undefined,
                  onClick: () => controller.goToPage(idx),
                },
                String(idx + 1),
              ),
            ),
      );
  },
});
