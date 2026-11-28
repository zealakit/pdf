import { createDragSession } from "@zealakit/ui-engine/drag";
import { isImeComposing, matchShortcut } from "@zealakit/ui-engine/keyboard";
import { isPrimaryPointer } from "@zealakit/ui-engine/pointer";
import type { PdfAnnotationRecord } from "@zealakit/pdf";

import { createSubscribableStore, type SubscribableStore } from "../store.js";

export type PdfEditorTool =
  | "select"
  | "highlight"
  | "ink"
  | "note"
  | "signature";

export type PdfSignaturePlacement = {
  readonly id: string;
  readonly pageIndex: number;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  readonly label: string;
};

export type PdfEditorState = {
  readonly activeTool: PdfEditorTool;
  readonly formValues: Readonly<Record<string, string | boolean>>;
  readonly annotations: readonly PdfAnnotationRecord[];
  readonly signatures: readonly PdfSignaturePlacement[];
  readonly canUndo: boolean;
  readonly canRedo: boolean;
};

export type PdfEditorExtensions = {
  readonly store: SubscribableStore<PdfEditorState>;
  readonly setTool: (tool: PdfEditorTool) => void;
  readonly setFormField: (name: string, value: string | boolean) => void;
  readonly addAnnotation: (ann: PdfAnnotationRecord) => void;
  readonly addSignature: (sig: PdfSignaturePlacement) => void;
  readonly bindSignatureDrag: (
    el: HTMLElement,
    sigId: string,
    getBounds: () => { readonly width: number; readonly height: number },
  ) => () => void;
  readonly bindEditorShortcuts: (el: HTMLElement) => () => void;
  readonly undo: () => void;
  readonly redo: () => void;
};

type SnapshotPayload = Pick<
  PdfEditorState,
  "formValues" | "annotations" | "signatures"
>;

export function createPdfEditorExtensions(): PdfEditorExtensions {
  const initialSnapshot: SnapshotPayload = {
    formValues: {},
    annotations: [],
    signatures: [],
  };
  const past: SnapshotPayload[] = [];
  const future: SnapshotPayload[] = [];

  const store = createSubscribableStore<PdfEditorState>({
    activeTool: "select",
    ...initialSnapshot,
    canUndo: false,
    canRedo: false,
  });

  const commit = (next: SnapshotPayload) => {
    const cur = store.getSnapshot();
    past.push({
      formValues: cur.formValues,
      annotations: cur.annotations,
      signatures: cur.signatures,
    });
    future.length = 0;
    store.setState((s) => ({
      ...s,
      ...next,
      canUndo: past.length > 0,
      canRedo: false,
    }));
  };

  const undo = () => {
    const prev = past.pop();
    if (prev === undefined) return;
    const cur = store.getSnapshot();
    future.push({
      formValues: cur.formValues,
      annotations: cur.annotations,
      signatures: cur.signatures,
    });
    store.setState((s) => ({
      ...s,
      ...prev,
      canUndo: past.length > 0,
      canRedo: future.length > 0,
    }));
  };

  const redo = () => {
    const next = future.pop();
    if (next === undefined) return;
    const cur = store.getSnapshot();
    past.push({
      formValues: cur.formValues,
      annotations: cur.annotations,
      signatures: cur.signatures,
    });
    store.setState((s) => ({
      ...s,
      ...next,
      canUndo: past.length > 0,
      canRedo: future.length > 0,
    }));
  };

  return {
    store,
    setTool(tool) {
      store.setState((s) => ({ ...s, activeTool: tool }));
    },
    setFormField(name, value) {
      const cur = store.getSnapshot();
      commit({
        formValues: { ...cur.formValues, [name]: value },
        annotations: cur.annotations,
        signatures: cur.signatures,
      });
    },
    addAnnotation(ann) {
      const cur = store.getSnapshot();
      commit({
        formValues: cur.formValues,
        annotations: [...cur.annotations, ann],
        signatures: cur.signatures,
      });
    },
    addSignature(sig) {
      const cur = store.getSnapshot();
      commit({
        formValues: cur.formValues,
        annotations: cur.annotations,
        signatures: [...cur.signatures, sig],
      });
    },
    bindSignatureDrag(el, sigId, getBounds) {
      let startSig: PdfSignaturePlacement | null = null;
      const session = createDragSession(el, {
        threshold: 2,
        onPress(ctx) {
          if (!isPrimaryPointer(ctx.event)) return;
          startSig =
            store.getSnapshot().signatures.find((s) => s.id === sigId) ?? null;
        },
        onMove(ctx) {
          if (startSig === null) return;
          const b = getBounds();
          const dx = ctx.delta.x / Math.max(1, b.width);
          const dy = ctx.delta.y / Math.max(1, b.height);
          const nx = Math.min(1 - startSig.width, Math.max(0, startSig.x + dx));
          const ny = Math.min(
            1 - startSig.height,
            Math.max(0, startSig.y + dy),
          );
          store.setState((s) => ({
            ...s,
            signatures: s.signatures.map((item) =>
              item.id === sigId ? { ...item, x: nx, y: ny } : item,
            ),
          }));
        },
        onEnd() {
          startSig = null;
        },
        onCancel() {
          if (startSig !== null) {
            const restore = startSig;
            store.setState((s) => ({
              ...s,
              signatures: s.signatures.map((item) =>
                item.id === sigId ? restore : item,
              ),
            }));
            startSig = null;
          }
        },
      });
      return () => session.destroy();
    },
    bindEditorShortcuts(el) {
      const onKeyDown = (e: KeyboardEvent) => {
        if (isImeComposing(e)) return;
        if (matchShortcut(e, "Mod+Z")) {
          e.preventDefault();
          undo();
        } else if (matchShortcut(e, "Mod+Shift+Z")) {
          e.preventDefault();
          redo();
        }
      };
      el.addEventListener("keydown", onKeyDown);
      return () => el.removeEventListener("keydown", onKeyDown);
    },
    undo,
    redo,
  };
}
