import { defineComponent, h, type PropType } from "vue";
import type { PdfDiffChange } from "@zealakit/pdf/diff";
import { pdfRectPtToCssRect } from "@zealakit/pdf-ui-core";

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
    pageHeightPt: {
      type: Number,
      default: 792,
    },
    pageWidthPt: {
      type: Number,
      default: 612,
    },
    rotation: {
      type: Number as PropType<0 | 90 | 180 | 270>,
      default: 0,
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
              ).map((r, rIdx) => {
                const css = pdfRectPtToCssRect(
                  r,
                  props.pageHeightPt,
                  props.scale,
                  props.rotation,
                  props.pageWidthPt,
                );
                return h("div", {
                  key: `${idx}-${rIdx}`,
                  "data-slot": "pdf-diff-rect",
                  "data-diff-kind": c.kind,
                  style: {
                    position: "absolute",
                    left: `${css.left}px`,
                    top: `${css.top}px`,
                    width: `${css.width}px`,
                    height: `${css.height}px`,
                    pointerEvents: "none",
                  },
                });
              }),
            ),
      );
    };
  },
});
