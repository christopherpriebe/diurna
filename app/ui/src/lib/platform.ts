/**
 * Small facts about the platform the window runs on, for words that name a
 * key: ⌘ on a Mac, Ctrl elsewhere.
 */

/** Whether `platform` (`navigator.platform`, or the user agent when that is empty) is an Apple system, where ⌘ is the command key. */
export function isApplePlatform(platform: string): boolean {
  return /mac|iphone|ipad|ipod/i.test(platform);
}

/** The key that undoes, spoken for this platform: `⌘Z` on a Mac, `Ctrl+Z` elsewhere. */
export function undoShortcut(platform: string = typeof navigator === "undefined" ? "" : navigator.platform || navigator.userAgent): string {
  return isApplePlatform(platform) ? "⌘Z" : "Ctrl+Z";
}

/** The `aria-keyshortcuts` value of the undo key for this platform (`Meta+Z` or `Control+Z`). */
export function undoKeyShortcuts(platform?: string): string {
  return undoShortcut(platform) === "⌘Z" ? "Meta+Z" : "Control+Z";
}
