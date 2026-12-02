/** An id for {@link describedByIds}, or a falsy value for an element that is not there. */
export type DescriptionId = string | false | null | undefined;

/**
 * The value of an `aria-describedby` attribute naming the elements that are
 * present: the truthy ids joined by a space, or `undefined` (no attribute)
 * when there are none.
 */
export function describedByIds(...ids: DescriptionId[]): string | undefined {
  return ids.filter(Boolean).join(" ") || undefined;
}
