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
  readonly setPageCount: (pageCount: number) => void;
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
  if (!Number.isFinite(z)) {
    return 1;
  }
  return Math.min(4, Math.max(0.25, Math.round(z * 100) / 100));
}

function scaleHeights(
  baseHeights: readonly number[],
  zoom: number,
): readonly number[] {
  if (zoom === 1) {
    return baseHeights;
  }
  return baseHeights.map((h) => Math.max(1, Math.round(h * zoom)));
}

export function createPdfViewerController(
  options?: PdfViewerControllerOptions,
): PdfViewerController {
  const pageCount = Math.max(0, options?.pageCount ?? 0);
  const initialZoom = clampZoom(options?.initialZoom ?? 1);
  let basePageHeights: readonly number[] =
    options?.pageHeights ?? Array.from({ length: pageCount }, () => 800);
  const heights = scaleHeights(basePageHeights, initialZoom);
  const initialPage =
    pageCount > 0
      ? Math.min(pageCount - 1, Math.max(0, options?.initialPage ?? 0))
      : 0;
  const store = createSubscribableStore<PdfViewerState>({
    status: pageCount > 0 ? "ready" : "idle",
    pageCount,
    currentPage: initialPage,
    zoom: initialZoom,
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
    store.setState((s) => {
      if (s.zoom === nextZoom && s.zoomMode === mode) {
        return s;
      }
      const nextHeights = scaleHeights(basePageHeights, nextZoom);
      return {
        ...s,
        zoom: nextZoom,
        zoomMode: mode,
        pageHeights: nextHeights,
        visibleRange: computeVirtualWindow(
          nextHeights,
          s.scrollTop,
          s.viewportHeight,
        ),
      };
    });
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
      const normalizedCount = Math.max(0, count);
      basePageHeights =
        nextHeights ?? Array.from({ length: normalizedCount }, () => 800);
      store.setState((s) => {
        const scaled = scaleHeights(basePageHeights, s.zoom);
        return {
          ...s,
          status: normalizedCount > 0 ? "ready" : "idle",
          pageCount: normalizedCount,
          currentPage: 0,
          scrollTop: 0,
          pageHeights: scaled,
          visibleRange: computeVirtualWindow(scaled, 0, s.viewportHeight),
          outline: outline ?? s.outline,
        };
      });
    },
    setPageCount(count) {
      const normalizedCount = Math.max(0, count);
      store.setState((s) => {
        if (s.pageCount === normalizedCount) {
          return s;
        }
        if (basePageHeights.length !== normalizedCount) {
          basePageHeights = Array.from(
            { length: normalizedCount },
            (_, i) => basePageHeights[i] ?? 800,
          );
        }
        const scaled = scaleHeights(basePageHeights, s.zoom);
        const currentPage =
          normalizedCount > 0
            ? Math.min(normalizedCount - 1, s.currentPage)
            : 0;
        return {
          ...s,
          status: normalizedCount > 0 ? "ready" : "idle",
          pageCount: normalizedCount,
          currentPage,
          pageHeights: scaled,
          visibleRange: computeVirtualWindow(
            scaled,
            s.scrollTop,
            s.viewportHeight,
          ),
        };
      });
    },
    goToPage,
    setZoom,
    setScrollViewport(scrollTop, viewportHeight) {
      store.setState((s) => {
        if (s.scrollTop === scrollTop && s.viewportHeight === viewportHeight) {
          return s;
        }
        return {
          ...s,
          scrollTop,
          viewportHeight,
          visibleRange: computeVirtualWindow(
            s.pageHeights,
            scrollTop,
            viewportHeight,
          ),
        };
      });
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
