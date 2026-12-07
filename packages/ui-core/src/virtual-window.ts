export type VirtualWindowRange = {
  readonly startIndex: number;
  readonly endIndex: number;
  readonly totalHeight: number;
  readonly offsets: readonly number[];
};

export class FenwickTree {
  private readonly tree: Float64Array;
  readonly length: number;

  constructor(sizeOrValues: number | readonly number[]) {
    if (typeof sizeOrValues === "number") {
      this.length = Math.max(0, sizeOrValues);
      this.tree = new Float64Array(this.length + 1);
    } else {
      this.length = sizeOrValues.length;
      this.tree = new Float64Array(this.length + 1);
      for (let i = 0; i < this.length; i += 1) {
        this.add(i, sizeOrValues[i] ?? 0);
      }
    }
  }

  add(index: number, delta: number): void {
    if (index < 0 || index >= this.length) return;
    let i = index + 1;
    while (i <= this.length) {
      this.tree[i] = (this.tree[i] ?? 0) + delta;
      i += i & -i;
    }
  }

  prefixSum(indexInclusive: number): number {
    if (indexInclusive < 0 || this.length === 0) return 0;
    const clamped = Math.min(this.length - 1, indexInclusive);
    let sum = 0;
    let i = clamped + 1;
    while (i > 0) {
      sum += this.tree[i] ?? 0;
      i -= i & -i;
    }
    return sum;
  }

  lowerBound(target: number): number {
    if (this.length === 0 || target <= 0) return 0;
    let idx = 0;
    let bit = 1;
    while (bit <= this.length) bit <<= 1;
    bit >>= 1;
    let acc = 0;
    while (bit > 0) {
      const next = idx + bit;
      if (next <= this.length && acc + (this.tree[next] ?? 0) < target) {
        acc += this.tree[next] ?? 0;
        idx = next;
      }
      bit >>= 1;
    }
    return Math.min(this.length - 1, idx);
  }
}

type CachedWindowEntry = {
  readonly tree: FenwickTree;
  readonly offsets: readonly number[];
  readonly totalHeight: number;
};

const windowIndexCache = new WeakMap<
  readonly number[],
  Map<number, CachedWindowEntry>
>();

function getOrBuildWindowIndex(
  pageHeights: readonly number[],
  gapPx: number,
): CachedWindowEntry {
  let byGap = windowIndexCache.get(pageHeights);
  if (byGap === undefined) {
    byGap = new Map();
    windowIndexCache.set(pageHeights, byGap);
  }
  const existing = byGap.get(gapPx);
  if (existing !== undefined) {
    return existing;
  }
  const count = pageHeights.length;
  const slots = Array.from({ length: count }, () => 0);
  const offsets: number[] = Array.from({ length: count }, () => 0);
  let y = 0;
  for (let i = 0; i < count; i += 1) {
    offsets[i] = y;
    const step =
      Math.max(1, pageHeights[i] ?? 800) + (i < count - 1 ? gapPx : 0);
    slots[i] = step;
    y += step;
  }
  const entry: CachedWindowEntry = {
    tree: new FenwickTree(slots),
    offsets,
    totalHeight: y,
  };
  byGap.set(gapPx, entry);
  return entry;
}

export function computeVirtualWindow(
  pageHeights: readonly number[],
  scrollTop: number,
  viewportHeight: number,
  gapPx = 12,
  overscan = 2,
): VirtualWindowRange {
  const count = pageHeights.length;
  if (count === 0) {
    return { startIndex: 0, endIndex: -1, totalHeight: 0, offsets: [] };
  }
  const { tree, offsets, totalHeight } = getOrBuildWindowIndex(
    pageHeights,
    gapPx,
  );
  const viewBottom = scrollTop + Math.max(1, viewportHeight);

  const first = tree.lowerBound(Math.max(0, scrollTop));
  const last = Math.max(first, tree.lowerBound(viewBottom));

  return {
    startIndex: Math.max(0, first - overscan),
    endIndex: Math.min(count - 1, last + overscan),
    totalHeight,
    offsets,
  };
}

export class LruPageCache<T> {
  private readonly capacity: number;
  private readonly maxBytes: number | undefined;
  private readonly getSize: ((value: T) => number) | undefined;
  private readonly map = new Map<
    string,
    { readonly value: T; readonly bytes: number }
  >();
  private readonly onEvict: ((value: T, key: string) => void) | undefined;
  private currentBytes = 0;

  constructor(
    capacity = 16,
    onEvict?: (value: T, key: string) => void,
    maxBytes?: number,
    getSize?: (value: T) => number,
  ) {
    this.capacity = Math.max(1, capacity);
    this.onEvict = onEvict;
    this.maxBytes = maxBytes;
    this.getSize = getSize;
  }

  get totalBytes(): number {
    return this.currentBytes;
  }

  get(key: string): T | undefined {
    const entry = this.map.get(key);
    if (entry === undefined) return undefined;
    this.map.delete(key);
    this.map.set(key, entry);
    return entry.value;
  }

  set(key: string, value: T): void {
    const existing = this.map.get(key);
    if (existing !== undefined) {
      this.currentBytes -= existing.bytes;
      this.map.delete(key);
    }
    const bytes = this.getSize ? Math.max(0, this.getSize(value)) : 0;
    while (
      this.map.size > 0 &&
      (this.map.size >= this.capacity ||
        (this.maxBytes !== undefined &&
          this.currentBytes + bytes > this.maxBytes))
    ) {
      const oldest = this.map.keys().next().value;
      if (oldest === undefined) break;
      const evicted = this.map.get(oldest);
      this.map.delete(oldest);
      if (evicted !== undefined) {
        this.currentBytes -= evicted.bytes;
        this.onEvict?.(evicted.value, oldest);
      }
    }
    this.map.set(key, { value, bytes });
    this.currentBytes += bytes;
  }

  has(key: string): boolean {
    return this.map.has(key);
  }

  get size(): number {
    return this.map.size;
  }

  clear(): void {
    if (this.onEvict) {
      for (const [k, entry] of this.map) this.onEvict(entry.value, k);
    }
    this.map.clear();
    this.currentBytes = 0;
  }
}
