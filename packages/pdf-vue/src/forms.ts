import { defineComponent, h, type PropType } from "vue";
import type { AcroFormField } from "@zealakit/pdf";

export const PdfFormLayer = defineComponent({
  name: "PdfFormLayer",
  props: {
    fields: {
      type: Array as PropType<readonly AcroFormField[]>,
      default: () => [],
    },
  },
  setup(props, { attrs, slots }) {
    return () =>
      h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-form-layer",
          "data-field-count": props.fields.length,
        },
        slots.default?.(),
      );
  },
});
