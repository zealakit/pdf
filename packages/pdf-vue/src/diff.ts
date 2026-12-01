import { defineComponent, h, type PropType } from "vue";
import type { PdfDiffChange } from "@zealakit/pdf/diff";

export const PdfDiffOverlay = defineComponent({
  name: "PdfDiffOverlay",
  props: {
    changes: {
      type: Array as PropType<readonly PdfDiffChange[]>,
      required: true,
    },
    pageIndex: {
      type: Number,
      required: true,
    },
    scale: {
      type: Number,
      default: 1,
    },
  },
  setup(props, { attrs, slots }) {
    return () => {
      const pageChanges = props.changes.filter(
        (c) =>
          c.pageIndexBase === props.pageIndex ||
          c.pageIndexRevised === props.pageIndex,
      );
      return h(
        "div",
        {
          ...attrs,
          "data-slot": "pdf-diff-overlay",
          "data-page-index": props.pageIndex,
          "data-change-count": pageChanges.length,
        },
        slots.default
          ? slots.default({ changes: pageChanges })
          : pageChanges.flatMap((c, idx) =>
              (c.pageIndexRevised === props.pageIndex
                ? c.revisedRectsPt
                : c.baseRectsPt
              ).map((r, rIdx) =>
                h("div", {
                  key: `${idx}-${rIdx}`,
                  "data-slot": "pdf-diff-rect",
                  "data-diff-kind": c.kind,
                  style: {
                    position: "absolute",
                    left: `${r.x * props.scale}px`,
                    top: `${r.y * props.scale}px`,
                    width: `${r.width * props.scale}px`,
                    height: `${r.height * props.scale}px`,
                    pointerEvents: "none",
                  },
                }),
              ),
            ),
      );
    };
  },
});
