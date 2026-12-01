import { defineComponent, h, type PropType } from "vue";
import type { PdfSignatureVerificationItem } from "@zealakit/pdf/sign";

export const PdfSignatureLayer = defineComponent({
  name: "PdfSignatureLayer",
  props: {
    signatures: {
      type: Array as PropType<readonly PdfSignatureVerificationItem[]>,
      default: () => [],
    },
  },
  setup(props, { attrs, slots }) {
    return () =>
      h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-signature-layer",
          "data-signature-count": props.signatures.length,
        },
        slots.default?.(),
      );
  },
});
