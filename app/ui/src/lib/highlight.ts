/**
 * Highlighting of search matches. The backend reports a match as a range of
 * Unicode scalar values (Rust `char`s); JavaScript strings are indexed in
 * UTF-16 code units, which differ for every character outside the Basic
 * Multilingual Plane (emoji, for one: one scalar, two code units). The
 * conversion lives here so no caller indexes a string with a backend offset.
 *
 * @module
 */
import type { TextRange } from "./api";

/** A piece of a text, and whether it is the match. */
export interface Segment {
  /** The piece of the text; never empty. */
  text: string;
  /** Whether this piece is the highlighted match. */
  match: boolean;
}

/**
 * The UTF-16 index in `text` of the `scalarOffset`-th Unicode scalar value.
 * An offset past the end gives `text.length`; a negative one gives 0.
 */
export function scalarToUtf16(text: string, scalarOffset: number): number {
  let index = 0;
  for (let scalars = 0; scalars < scalarOffset && index < text.length; scalars++) {
    // A surrogate pair is one scalar value and two code units.
    index += (text.codePointAt(index) ?? 0) > 0xffff ? 2 : 1;
  }
  return index;
}

/**
 * Split `text` around `range` (scalar offsets) into up to three segments:
 * before, match, after. Empty pieces are left out. With no range, an empty
 * range or one outside the text, the text is one plain segment (an empty text
 * gives none).
 */
export function highlightSegments(text: string, range: TextRange | null): Segment[] {
  const start = range ? scalarToUtf16(text, range.start) : 0;
  const end = range ? scalarToUtf16(text, range.end) : 0;
  if (!range || end <= start) return text === "" ? [] : [{ text, match: false }];
  const pieces: Segment[] = [
    { text: text.slice(0, start), match: false },
    { text: text.slice(start, end), match: true },
    { text: text.slice(end), match: false },
  ];
  return pieces.filter((piece) => piece.text !== "");
}
