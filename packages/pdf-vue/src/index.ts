import {
  cloneVNode,
  defineComponent,
  h,
  inject,
  isVNode,
  onBeforeUnmount,
  onMounted,
  provide,
  ref,
  watch,
  type InjectionKey,
  type PropType,
  type VNode,
} from "vue";
import { PdfError } from "@zealakit/pdf";
import {
  createPdfViewerController,
  type PdfViewerController,
} from "@zealakit/pdf-ui-core/view";

export type PdfVueContext = {
  readonly controller: PdfViewerController;
};

export const PDF_CTX_KEY: InjectionKey<PdfVueContext> = Symbol(
  "zealakit-pdf-vue-ctx",
);

export function usePdfVueCtx(): PdfVueContext {
  const ctx = inject(PDF_CTX_KEY, null);
  if (ctx === null) {
    throw new PdfError(
      "PDF6001_MISSING_CONTEXT",
      "ui",
      "PDF primitives must be rendered inside PdfRoot.",
      false,
    );
  }
  return ctx;
}

function renderAsChild(
  asChild: boolean | undefined,
  tag: "div" | "nav" | "button",
  props: Record<string, unknown>,
  slotFn: (() => VNode[]) | undefined,
): VNode {
  const children = slotFn ? slotFn() : [];
  if (asChild === true) {
    const first = children[0];
    if (children.length !== 1 || !isVNode(first)) {
      throw new PdfError(
        "PDF6002_INVALID_AS_CHILD",
        "ui",
        "asChild requires a single valid VNode child.",
        false,
      );
    }
    return cloneVNode(first, props);
  }
  return h(tag, props, children);
}

export const PdfRoot = defineComponent({
  name: "PdfRoot",
  props: {
    asChild: { type: Boolean, default: false },
    pageCount: { type: Number, default: 0 },
    initialPage: { type: Number, default: 0 },
    initialZoom: { type: Number, default: 1 },
    controller: {
      type: Object as PropType<PdfViewerController>,
      default: undefined,
    },
  },
  setup(props, { slots, attrs }) {
    const rootEl = ref<HTMLElement | null>(null);
    const controller =
      props.controller ??
      createPdfViewerController({
        pageCount: props.pageCount,
        initialPage: props.initialPage,
        initialZoom: props.initialZoom,
      });
    const snap = ref(controller.store.getSnapshot());
    let unbind: (() => void) | null = null;
    const unsub = controller.store.subscribe(() => {
      snap.value = controller.store.getSnapshot();
    });

    watch(
      () => props.pageCount,
      (nextCount) => {
        controller.setPageCount(nextCount);
      },
    );

    onMounted(() => {
      if (rootEl.value !== null) unbind = controller.bindRegion(rootEl.value);
    });
    onBeforeUnmount(() => {
      unsub();
      unbind?.();
      if (props.controller === undefined) {
        controller.destroy();
      }
    });

    provide(PDF_CTX_KEY, { controller });

    return () =>
      renderAsChild(
        props.asChild,
        "div",
        {
          ...attrs,
          ref: (el: unknown) => {
            const next = el instanceof HTMLElement ? el : null;
            if (rootEl.value !== next) {
              rootEl.value = next;
            }
          },
          "data-slot": "pdf-root",
          "data-state": snap.value.status,
          "data-current-page": String(snap.value.currentPage),
          "data-page-count": String(snap.value.pageCount),
          tabindex: attrs["tabindex"] ?? 0,
          role: (attrs["role"] as string | undefined) ?? "region",
        },
        slots.default,
      );
  },
});

export const PdfViewport = defineComponent({
  name: "PdfViewport",
  props: { asChild: { type: Boolean, default: false } },
  setup(props, { slots, attrs }) {
    const { controller } = usePdfVueCtx();
    const zoom = ref(controller.store.getSnapshot().zoom);
    const unsub = controller.store.subscribe(() => {
      const nextZoom = controller.store.getSnapshot().zoom;
      if (zoom.value !== nextZoom) {
        zoom.value = nextZoom;
      }
    });
    onBeforeUnmount(unsub);
    const userOnScroll = attrs["onScroll"] as ((e: Event) => void) | undefined;
    return () =>
      renderAsChild(
        props.asChild,
        "div",
        {
          ...attrs,
          "data-slot": "pdf-viewport",
          "data-zoom": String(zoom.value),
          onScroll: (e: Event) => {
            const el = e.currentTarget as HTMLElement | null;
            if (el !== null) {
              controller.setScrollViewport(el.scrollTop, el.clientHeight);
            }
            userOnScroll?.(e);
          },
        },
        slots.default,
      );
  },
});

export const PdfPage = defineComponent({
  name: "PdfPage",
  props: {
    pageIndex: { type: Number, required: true },
    asChild: { type: Boolean, default: false },
  },
  setup(props, { slots, attrs }) {
    const { controller } = usePdfVueCtx();
    const isActive = ref(
      controller.store.getSnapshot().currentPage === props.pageIndex,
    );
    const unsub = controller.store.subscribe(() => {
      const nextActive =
        controller.store.getSnapshot().currentPage === props.pageIndex;
      if (isActive.value !== nextActive) {
        isActive.value = nextActive;
      }
    });
    onBeforeUnmount(unsub);
    return () =>
      renderAsChild(
        props.asChild,
        "div",
        {
          ...attrs,
          "data-slot": "pdf-page",
          "data-page-index": String(props.pageIndex),
          "data-active": isActive.value ? "true" : "false",
        },
        slots.default,
      );
  },
});

export const PdfToolbar = defineComponent({
  name: "PdfToolbar",
  props: { asChild: { type: Boolean, default: false } },
  setup(props, { slots, attrs }) {
    return () =>
      renderAsChild(
        props.asChild,
        "div",
        { ...attrs, "data-slot": "pdf-toolbar", role: "toolbar" },
        slots.default,
      );
  },
});
