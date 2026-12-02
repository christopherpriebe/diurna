/**
 * Text comparison shared by the demo's orderings, which must agree with the
 * Rust store's.
 *
 * @module
 */

/** Code-unit order, like Rust's `str` comparison (`localeCompare` would not be). */
export function compareText(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}
