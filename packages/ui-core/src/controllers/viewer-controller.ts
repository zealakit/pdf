import { announce, createRegion } from "@zealakit/ui-engine";
import { isImeComposing, matchShortcut } from "@zealakit/ui-engine/keyboard";
import type { PdfOutlineNode, PdfSearchMatch } from "@zealakit/pdf";

import { createSubscribableStore, type SubscribableStore } from "../store.js";
import {
  computeVirtualWindow,
  type VirtualWindowRange,
} from "../virtual-window.js";

export type PdfZoomMode = "custom" | "fit-width" | "fit-page";

export type PdfViewerState = {
  readonly status: "idle" | "loading" | "ready" | "error";
  readonly pageCount: number;
  readonly currentPage: number;
  readonly zoom: number;
  readonly zoomMode: PdfZoomMode;
  readonly scrollTop: number;
  readonly viewportHeight: number;
  readonly pageHeights: readonly number[];
  readonly visibleRange: VirtualWindowRange;
  readonly outline: readonly PdfOutlineNode[];
  readonly searchQuery: string;
  readonly searchHits: readonly PdfSearchMatch[];
  readonly activeHitIndex: number;
  readonly hiddenLayerIds: readonly string[];
};

export type PdfViewerControllerOptions = {
  readonly pageCount?: number | undefined;
  readonly initialPage?: number | undefined;
  readonly initialZoom?: number | undefined;
  readonly pageHeights?: readonly number[] | undefined;
};

export type PdfViewerController = {
  readonly store: SubscribableStore<PdfViewerState>;
  readonly bindRegion: (el: HTMLElement) => () => void;
  readonly setDocumentInfo: (
    pageCount: number,
    pageHeights?: readonly number[],
    outline?: readonly PdfOutlineNode[],
  ) => void;
  readonly goToPage: (pageIndex: number) => void;
  readonly setZoom: (zoom: number, mode?: PdfZoomMode) => void;
  readonly setScrollViewport: (
    scrollTop: number,
    viewportHeight: number,
  ) => void;
  readonly setSearchResults: (
    query: string,
    hits: readonly PdfSearchMatch[],
  ) => void;
  readonly nextSearchHit: () => void;
  readonly prevSearchHit: () => void;
  readonly setHiddenLayerIds: (ids: readonly string[]) => void;
  readonly toggleLayerVisibility: (layerId: string) => void;
  readonly destroy: () => void;
};

function clampZoom(z: number): number {
  return Math.min(4, Math.max(0.25, Math.round(z * 100) / 100));
}

export function createPdfViewerController(
  options?: PdfViewerControllerOptions,
): PdfViewerController {
  const pageCount = Math.max(0, options?.pageCount ?? 0);
  const heights =
    options?.pageHeights ?? Array.from({ length: pageCount }, () => 800);
  const initialPage =
    pageCount > 0
      ? Math.min(pageCount - 1, Math.max(0, options?.initialPage ?? 0))
      : 0;
  const store = createSubscribableStore<PdfViewerState>({
    status: pageCount > 0 ? "ready" : "idle",
    pageCount,
    currentPage: initialPage,
    zoom: clampZoom(options?.initialZoom ?? 1),
    zoomMode: "custom",
    scrollTop: 0,
    viewportHeight: 800,
    pageHeights: heights,
    visibleRange: computeVirtualWindow(heights, 0, 800),
    outline: [],
    searchQuery: "",
    searchHits: [],
    activeHitIndex: -1,
    hiddenLayerIds: [],
  });

  const goToPage = (pageIndex: number): void => {
    store.setState((s) => {
      if (s.pageCount === 0) return s;
      const clamped = Math.min(s.pageCount - 1, Math.max(0, pageIndex));
      if (clamped === s.currentPage) return s;
      const nextScroll = s.visibleRange.offsets[clamped] ?? 0;
      announce(`Page ${clamped + 1} of ${s.pageCount}`, {
        politeness: "polite",
      });
      return {
        ...s,
        currentPage: clamped,
        scrollTop: nextScroll,
        visibleRange: computeVirtualWindow(
          s.pageHeights,
          nextScroll,
          s.viewportHeight,
        ),
      };
    });
  };

  const setZoom = (zoom: number, mode: PdfZoomMode = "custom"): void => {
    const nextZoom = clampZoom(zoom);
    store.setState((s) => ({
      ...s,
      zoom: nextZoom,
      zoomMode: mode,
    }));
  };

  return {
    store,
    bindRegion(el: HTMLElement): () => void {
      const region = createRegion({ element: el, label: "PDF Viewer" });
      const onKeyDown = (e: KeyboardEvent) => {
        if (isImeComposing(e)) return;
        const st = store.getSnapshot();
        if (matchShortcut(e, "PageDown") || e.key === "ArrowRight") {
          e.preventDefault();
          goToPage(st.currentPage + 1);
        } else if (matchShortcut(e, "PageUp") || e.key === "ArrowLeft") {
          e.preventDefault();
          goToPage(st.currentPage - 1);
        } else if (matchShortcut(e, "Mod+=")) {
          e.preventDefault();
          setZoom(st.zoom + 0.25);
        } else if (matchShortcut(e, "Mod+-")) {
          e.preventDefault();
          setZoom(st.zoom - 0.25);
        } else if (matchShortcut(e, "Mod+0")) {
          e.preventDefault();
          setZoom(1, "fit-page");
        }
      };
      el.addEventListener("keydown", onKeyDown);
      return () => {
        el.removeEventListener("keydown", onKeyDown);
        region.release();
      };
    },
    setDocumentInfo(count, nextHeights, outline) {
      const h = nextHeights ?? Array.from({ length: count }, () => 800);
      store.setState((s) => ({
        ...s,
        status: count > 0 ? "ready" : "idle",
        pageCount: count,
        currentPage: 0,
        pageHeights: h,
        visibleRange: computeVirtualWindow(h, 0, s.viewportHeight),
        outline: outline ?? s.outline,
      }));
    },
    goToPage,
    setZoom,
    setScrollViewport(scrollTop, viewportHeight) {
      store.setState((s) => ({
        ...s,
        scrollTop,
        viewportHeight,
        visibleRange: computeVirtualWindow(
          s.pageHeights,
          scrollTop,
          viewportHeight,
        ),
      }));
    },
    setSearchResults(query, hits) {
      store.setState((s) => ({
        ...s,
        searchQuery: query,
        searchHits: hits,
        activeHitIndex: hits.length > 0 ? 0 : -1,
      }));
      if (hits.length > 0 && hits[0] !== undefined) {
        goToPage(hits[0].pageIndex);
      }
    },
    nextSearchHit() {
      const st = store.getSnapshot();
      if (st.searchHits.length === 0) return;
      const nextIdx = (st.activeHitIndex + 1) % st.searchHits.length;
      const hit = st.searchHits[nextIdx];
      store.setState((s) => ({ ...s, activeHitIndex: nextIdx }));
      if (hit !== undefined) goToPage(hit.pageIndex);
    },
    prevSearchHit() {
      const st = store.getSnapshot();
      if (st.searchHits.length === 0) return;
      const prevIdx =
        (st.activeHitIndex - 1 + st.searchHits.length) % st.searchHits.length;
      const hit = st.searchHits[prevIdx];
      store.setState((s) => ({ ...s, activeHitIndex: prevIdx }));
      if (hit !== undefined) goToPage(hit.pageIndex);
    },
    setHiddenLayerIds(ids: readonly string[]) {
      store.setState((s) => ({ ...s, hiddenLayerIds: [...ids] }));
    },
    toggleLayerVisibility(layerId: string) {
      store.setState((s) => {
        const exists = s.hiddenLayerIds.includes(layerId);
        return {
          ...s,
          hiddenLayerIds: exists
            ? s.hiddenLayerIds.filter((id) => id !== layerId)
            : [...s.hiddenLayerIds, layerId],
        };
      });
    },
    destroy() {
      // No background timers to tear down
    },
  };
}
