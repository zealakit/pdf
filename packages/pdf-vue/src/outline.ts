import { defineComponent, h, onBeforeUnmount, ref } from "vue";

import { usePdfVueCtx } from "./index.js";

export const PdfOutline = defineComponent({
  name: "PdfOutline",
  setup(_, { slots, attrs }) {
    const { controller } = usePdfVueCtx();
    const outline = ref(controller.store.getSnapshot().outline);
    const unsub = controller.store.subscribe(() => {
      outline.value = controller.store.getSnapshot().outline;
    });
    onBeforeUnmount(unsub);

    return () =>
      h(
        "nav",
        {
          ...attrs,
          "data-slot": "pdf-outline",
          "aria-label": "Document outline",
        },
        slots.default
          ? slots.default({ outline: outline.value })
          : outline.value.map((n) =>
              h(
                "button",
                {
                  type: "button",
                  onClick: () => controller.goToPage(n.pageIndex ?? 0),
                },
                n.title,
              ),
            ),
      );
  },
});
