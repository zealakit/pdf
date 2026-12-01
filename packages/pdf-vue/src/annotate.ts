import { defineComponent, h, type PropType } from "vue";
import type { PdfAnnotationRecord } from "@zealakit/pdf";

export const PdfAnnotationLayer = defineComponent({
  name: "PdfAnnotationLayer",
  props: {
    annotations: {
      type: Array as PropType<readonly PdfAnnotationRecord[]>,
      default: () => [],
    },
  },
  setup(props, { attrs, slots }) {
    return () =>
      h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-annotation-layer",
          "data-annotation-count": props.annotations.length,
        },
        slots.default?.(),
      );
  },
});
