import { defineComponent, h, onBeforeUnmount, ref } from "vue";

import { usePdfVueCtx } from "./index.js";

export const PdfSearchBar = defineComponent({
  name: "PdfSearchBar",
  setup(_, { attrs, slots }) {
    const { controller } = usePdfVueCtx();
    const snap = ref(controller.store.getSnapshot());
    const unsub = controller.store.subscribe(() => {
      snap.value = controller.store.getSnapshot();
    });
    onBeforeUnmount(unsub);

    return () =>
      h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-search-bar",
          "data-hit-count": snap.value.searchHits.length,
          "data-active-hit": snap.value.activeHitIndex,
          role: "search",
        },
        slots.default?.(),
      );
  },
});
