/** A class-list entry: a class name, or a falsy value that is skipped. */
export type ClassValue = string | false | null | undefined;

/**
 * Join the truthy entries of `values` into a space-separated `class` string.
 * Lets components write `cond && "btn-x"` inline instead of building arrays by hand.
 */
export function classNames(...values: ClassValue[]): string {
  return values.filter(Boolean).join(" ");
}
