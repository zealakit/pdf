import type * as MdxPipelineNs from "./mdx/index.js";
import type * as RenderPipelineNs from "./render/index.js";
import { PdfError } from "./types.js";

export type MdxPipelineModule = typeof MdxPipelineNs;
export type RenderPipelineModule = typeof RenderPipelineNs;

let mdxPromise: Promise<MdxPipelineModule> | null = null;
let renderPromise: Promise<RenderPipelineModule> | null = null;

function throwIfAborted(signal?: AbortSignal): void {
  if (signal?.aborted) {
    throw new PdfError(
      "PDF1005_ABORTED",
      "runtime",
      "Lazy pipeline load aborted.",
      true,
    );
  }
}

export async function loadMdxPipeline(
  signal?: AbortSignal,
): Promise<MdxPipelineModule> {
  throwIfAborted(signal);
  if (mdxPromise === null) {
    mdxPromise = import("./mdx/index.js").catch((err: unknown) => {
      mdxPromise = null;
      throw err;
    });
  }
  const mod = await mdxPromise;
  throwIfAborted(signal);
  return mod;
}

export async function loadRenderPipeline(
  signal?: AbortSignal,
): Promise<RenderPipelineModule> {
  throwIfAborted(signal);
  if (renderPromise === null) {
    renderPromise = import("./render/index.js").catch((err: unknown) => {
      renderPromise = null;
      throw err;
    });
  }
  const mod = await renderPromise;
  throwIfAborted(signal);
  return mod;
}

export function resetLazyPipelines(): void {
  mdxPromise = null;
  renderPromise = null;
}
