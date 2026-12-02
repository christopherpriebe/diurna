/**
 * Overlap lanes: side-by-side placement of items that share vertical space.
 */
import type { Minutes } from "../dates";

/** A vertical extent used for lane assignment, in minutes (column coordinates). */
export interface Extent {
  start: Minutes;
  end: Minutes;
}

/** Position of an item among the overlapping items of its cluster. */
export interface Lane {
  /** Zero-based column index inside the cluster. */
  lane: number;
  /** Number of columns of the cluster. */
  lanes: number;
}

/**
 * Overlap lanes, after the prototype's `layoutLanes`.
 *
 * Items are sorted by start (longer first on ties) and packed into the first
 * free lane. Items that chain together by overlap form a cluster; every item of
 * a cluster gets the cluster's lane count, so widths are equal inside it.
 * Touching extents (one ends where the next starts) do not overlap.
 *
 * @returns One entry per input extent, in input order.
 */
export function assignLanes(extents: readonly Extent[]): Lane[] {
  const order = extents
    .map((_, i) => i)
    .sort((a, b) => {
      const x = extents[a] as Extent;
      const y = extents[b] as Extent;
      return x.start - y.start || y.end - x.end || a - b;
    });
  const out: Lane[] = extents.map(() => ({ lane: 0, lanes: 1 }));
  let cluster: number[] = [];
  let laneEnds: number[] = [];
  let clusterEnd = -Infinity;
  const flush = () => {
    for (const i of cluster) (out[i] as Lane).lanes = laneEnds.length;
    cluster = [];
    laneEnds = [];
    clusterEnd = -Infinity;
  };
  for (const i of order) {
    const e = extents[i] as Extent;
    if (cluster.length > 0 && e.start >= clusterEnd) flush();
    let lane = laneEnds.findIndex((end) => end <= e.start);
    if (lane < 0) {
      lane = laneEnds.length;
      laneEnds.push(e.end);
    } else {
      laneEnds[lane] = e.end;
    }
    (out[i] as Lane).lane = lane;
    cluster.push(i);
    clusterEnd = Math.max(clusterEnd, e.end);
  }
  flush();
  return out;
}
