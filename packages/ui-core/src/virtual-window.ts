export type VirtualWindowRange = {
  readonly startIndex: number;
  readonly endIndex: number;
  readonly totalHeight: number;
  readonly offsets: readonly number[];
};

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
  const offsets: number[] = [];
  let y = 0;
  for (let i = 0; i < count; i += 1) {
    offsets.push(y);
    y += Math.max(1, pageHeights[i] ?? 800) + (i < count - 1 ? gapPx : 0);
  }
  const totalHeight = y;
  const viewBottom = scrollTop + Math.max(1, viewportHeight);

  let first = 0;
  while (
    first < count - 1 &&
    (offsets[first] ?? 0) + (pageHeights[first] ?? 800) < scrollTop
  ) {
    first += 1;
  }
  let last = first;
  while (last < count - 1 && (offsets[last] ?? 0) < viewBottom) {
    last += 1;
  }

  return {
    startIndex: Math.max(0, first - overscan),
    endIndex: Math.min(count - 1, last + overscan),
    totalHeight,
    offsets,
  };
}

export class LruPageCache<T> {
  private readonly capacity: number;
  private readonly map = new Map<string, T>();
  private readonly onEvict: ((value: T, key: string) => void) | undefined;

  constructor(capacity = 16, onEvict?: (value: T, key: string) => void) {
    this.capacity = Math.max(1, capacity);
    this.onEvict = onEvict;
  }

  get(key: string): T | undefined {
    const val = this.map.get(key);
    if (val === undefined) return undefined;
    this.map.delete(key);
    this.map.set(key, val);
    return val;
  }

  set(key: string, value: T): void {
    if (this.map.has(key)) {
      this.map.delete(key);
    } else if (this.map.size >= this.capacity) {
      const oldest = this.map.keys().next().value;
      if (oldest !== undefined) {
        const evicted = this.map.get(oldest);
        this.map.delete(oldest);
        if (evicted !== undefined) this.onEvict?.(evicted, oldest);
      }
    }
    this.map.set(key, value);
  }

  has(key: string): boolean {
    return this.map.has(key);
  }

  get size(): number {
    return this.map.size;
  }

  clear(): void {
    if (this.onEvict) {
      for (const [k, v] of this.map) this.onEvict(v, k);
    }
    this.map.clear();
  }
}
