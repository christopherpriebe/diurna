import { expect } from "vitest";

/**
 * Fails when `value` has a key outside `allowed`, so a typo in a shared `*_cases.json` file cannot go unread.
 * The Rust runners do the same with `deny_unknown_fields`.
 *
 * @param value One object of the case file.
 * @param allowed Every key the runner reads, plus `note`.
 * @param label Names the object in the failure message.
 */
export function expectKnownKeys(value: object, allowed: readonly string[], label: string): void {
  expect(
    Object.keys(value).filter((k) => !allowed.includes(k)),
    `${label}: unknown keys`,
  ).toEqual([]);
}

/**
 * Fails when two cases of a shared `*_cases.json` file have the same `name`, so a failure message always names one case.
 * The Rust runners assert the same.
 *
 * @param items The cases (or scenarios, or tables) of the file.
 */
export function expectUniqueNames(items: readonly { name: string }[]): void {
  expect(new Set(items.map((i) => i.name)).size, "duplicate case names").toBe(items.length);
}
