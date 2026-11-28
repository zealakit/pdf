import { defineComponent, h, type PropType } from "vue";
import type { PdfLayerInfo } from "@zealakit/pdf";

export const PdfLayerList = defineComponent({
  name: "PdfLayerList",
  props: {
    layers: {
      type: Array as PropType<readonly PdfLayerInfo[]>,
      required: true,
    },
    hiddenLayerIds: {
      type: Array as PropType<readonly string[]>,
      default: () => [],
    },
    onToggleLayer: {
      type: Function as PropType<
        (layerId: string, nextVisible: boolean) => void
      >,
      default: undefined,
    },
  },
  setup(props, { attrs, slots }) {
    return () => {
      const hiddenSet = new Set(props.hiddenLayerIds);
      return h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-layer-list",
          "data-layer-count": props.layers.length,
        },
        slots.default
          ? slots.default({ layers: props.layers })
          : props.layers.map((layer) => {
              const visible = hiddenSet.has(layer.id) ? false : layer.visible;
              return h(
                "button",
                {
                  key: layer.id,
                  type: "button",
                  "data-slot": "pdf-layer-item",
                  "data-layer-id": layer.id,
                  "data-layer-visible": String(visible),
                  "aria-pressed": visible,
                  disabled: layer.locked,
                  onClick: () => props.onToggleLayer?.(layer.id, !visible),
                },
                layer.name,
              );
            }),
      );
    };
  },
});
