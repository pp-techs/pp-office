// Where rows or columns sit: a default size plus the ones that differ.

export class Axis {
  private idx: number[] = [];
  private size: number[] = [];
  /** Sum of (size - default) over the overrides up to and including each one. */
  private cum: number[] = [];

  constructor(readonly def: number, overrides: [number, number][] = []) {
    overrides.sort((a, b) => a[0] - b[0]);
    let sum = 0;
    for (const [i, s] of overrides) {
      this.idx.push(i);
      this.size.push(s);
      sum += s - def;
      this.cum.push(sum);
    }
  }

  /** Number of overrides with index < i. */
  private before(i: number): number {
    let lo = 0;
    let hi = this.idx.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (this.idx[mid] < i) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  /** Offset of the start of item `i` (1-based). */
  pos(i: number): number {
    const k = this.before(i);
    return (i - 1) * this.def + (k > 0 ? this.cum[k - 1] : 0);
  }

  sizeOf(i: number): number {
    const k = this.before(i);
    return this.idx[k] === i ? this.size[k] : this.def;
  }

  /** The item containing offset `px` (clamped to 1 at the start). */
  at(px: number): number {
    if (px <= 0) return 1;
    // Last override that starts at or before px.
    let lo = 0;
    let hi = this.idx.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      const start = (this.idx[mid] - 1) * this.def + (mid > 0 ? this.cum[mid - 1] : 0);
      if (start <= px) lo = mid + 1;
      else hi = mid;
    }
    const k = lo - 1;
    if (k < 0) return Math.floor(px / this.def) + 1;
    const start = (this.idx[k] - 1) * this.def + (k > 0 ? this.cum[k - 1] : 0);
    const end = start + this.size[k];
    if (px < end) return this.idx[k];
    return this.idx[k] + 1 + Math.floor((px - end) / this.def);
  }

  hidden(i: number): boolean {
    return this.sizeOf(i) === 0;
  }
}
