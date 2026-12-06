/**
 * State of the quick-add line: the text, its parse into readings, and the add.
 *
 * Typing does not parse at once. {@link QuickAdd.setInput} stores the text and
 * (re)starts a debounce timer; when it fires, `api.parseReadings` is asked for
 * the text against the selected date. {@link QuickAdd.commit} (Enter) adds the
 * reading for the text as it is at that moment, parsing first if the shown
 * readings are not for exactly that text.
 *
 * ## States
 *
 * - **idle**: no timer, no request in flight. The text is empty, or the shown
 *   readings were parsed from exactly the current text.
 * - **debouncing**: `timer` is set. The text or the selected date changed and
 *   the parse is yet to be requested. The shown readings are for older text
 *   and stay on screen until an answer replaces them.
 * - **parsing**: a request is in flight for the current text (`parsedText` is
 *   `null`). The shown readings, if any, stay on screen meanwhile.
 * - **committing**: orthogonal to the three above. `adding` is set from Enter
 *   until the add settled. Typing stays possible; further Enters are ignored.
 *
 * ## Fields
 *
 * - `generation`: bumped by everything that makes an in-flight answer obsolete
 *   (new text, a new request, clearing, disposal). A request remembers the
 *   number it started with and shows its answer only if that is still current.
 * - `parsedText`: the text the shown readings were parsed from. `null` when
 *   there are none, and while a request that will replace them is in flight
 *   (they may be for another selected date, so they are not trusted).
 * - `latestRequest`: the newest request, kept after it settled; lets a commit
 *   for the same text wait for it instead of asking again.
 * - `timer`: the debounce timer, set only while debouncing.
 *
 * ## Invariants
 *
 * - When `parsedText` is not `null`, `readings` and `error` are the answer for
 *   that text.
 * - A commit trusts the shown readings only when no timer is set and
 *   `parsedText` equals the text; while debouncing it always asks again.
 * - At most one timer exists, and at most one answer is shown per generation.
 * - An answer never changes the text; only `setInput`, `clear` and a commit
 *   (when the text is still the one it added) do.
 *
 * @module
 */
import { type Accessor, batch, createEffect, createSignal, on, onCleanup } from "solid-js";
import type { Api, ApiError, QuickReading } from "../lib/api";
import { normalizeError } from "../lib/api";
import type { DateString } from "../lib/dates";

/** Delay between the last keystroke and the parse request. */
export const PARSE_DEBOUNCE_MS = 100;

/** Reactive state of the quick-add line. */
export interface QuickAdd {
  /** The text in the input. */
  input: Accessor<string>;
  /** Replace the text; the parse follows after a short pause. An empty text clears at once. */
  setInput: (text: string) => void;
  /** The readings of the latest parse, best first (the core's and those of plugin parsers, D55); empty while the text is empty or could not be parsed. */
  readings: Accessor<QuickReading[]>;
  /** The reading that Enter would add, or `null`. */
  current: Accessor<QuickReading | null>;
  /** Index of {@link QuickAdd.current} in {@link QuickAdd.readings}. */
  index: Accessor<number>;
  /** The error of the latest parse or add, or `null`. */
  error: Accessor<ApiError | null>;
  /** Step to the next (`1`) or previous (`-1`) reading, wrapping around. */
  cycle: (step: 1 | -1) => void;
  /** Make the reading at `at` (an index into {@link QuickAdd.readings}) the current one, for a click on an alternative; out of range does nothing. */
  select: (at: number) => void;
  /**
   * Add the reading of the text as it is now (parsing first if the shown readings are for older text).
   * Clears the input on success unless the text changed meanwhile (text typed during the add stays).
   * A failure is shown in {@link QuickAdd.error} only while the text is still the one that failed.
   *
   * Pressing Enter while an add is running is ignored: the call returns at once and the text stays.
   * Empty text is ignored too.
   */
  commit: () => Promise<void>;
  /** Drop the text, the readings and any error, and cancel a pending parse. */
  clear: () => void;
}

/**
 * Create the quick-add state. Typing parses through `api.parseReadings`
 * against the selected date, debounced by {@link PARSE_DEBOUNCE_MS}; an answer
 * for text that has since changed (or for an earlier selected date) is
 * discarded. `onAdded` runs after `api.quickAdd` succeeded, with the id of the
 * created item (or todo), the reading that made it and the warnings the add
 * reported (the words of a `/todo` line that could not be used).
 *
 * Call it inside a reactive owner: a changed `selected` date re-reads the
 * text, and disposal of the owner cancels the timer and drops late answers.
 */
export function createQuickAdd(
  api: Api,
  selected: Accessor<DateString>,
  onAdded: (itemId: string, reading: QuickReading, warnings: string[], undoStep: number | null) => void,
): QuickAdd {
  const [input, setInputSignal] = createSignal("");
  const [readings, setReadings] = createSignal<QuickReading[]>([]);
  const [index, setIndex] = createSignal(0);
  const [error, setError] = createSignal<ApiError | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  let parsedText: string | null = null;
  let latestRequest: { text: string; answer: Promise<QuickReading[]> } | null = null;
  let adding = false;

  const isDebouncing = () => timer !== undefined;

  const cancelTimer = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  onCleanup(() => {
    cancelTimer();
    generation++;
  });

  /** Show the outcome of parsing `text`: its readings, or none and the failure. */
  const showParse = (text: string, found: QuickReading[], failure: ApiError | null) =>
    batch(() => {
      parsedText = text;
      setReadings(found);
      setIndex(0);
      setError(failure);
    });

  /**
   * Ask the backend to parse `text`. The returned promise carries the answer
   * (and rejects with the failure) whatever happens meanwhile; the shown state
   * only follows it while nothing newer has started.
   */
  const request = (text: string): Promise<QuickReading[]> => {
    cancelTimer();
    const mine = ++generation;
    parsedText = null; // the shown readings may be for another date; do not trust them while this runs
    const answer = api.parseReadings(text.trim(), selected());
    latestRequest = { text, answer };
    answer.then(
      (found) => {
        if (mine === generation) showParse(text, found, null);
      },
      (e: unknown) => {
        if (mine === generation) showParse(text, [], normalizeError(e));
      },
    );
    return answer;
  };

  /** (Re)start the debounce: the parse of the then-current text is requested when it fires. */
  const scheduleParse = () => {
    cancelTimer();
    timer = setTimeout(() => void request(input()), PARSE_DEBOUNCE_MS);
  };

  const clear = () => {
    cancelTimer();
    generation++;
    parsedText = null;
    latestRequest = null;
    batch(() => {
      setInputSignal("");
      setReadings([]);
      setIndex(0);
      setError(null);
    });
  };

  const setInput = (text: string) => {
    if (text.trim() === "") {
      clear();
      return;
    }
    setInputSignal(text);
    generation++; // an answer for the older text must not replace what comes next
    scheduleParse();
  };

  // Dates in the line (`tue`, `tomorrow`) resolve against the selection, so a new selection re-reads it.
  createEffect(
    on(
      selected,
      () => {
        if (input().trim() !== "") scheduleParse();
      },
      { defer: true },
    ),
  );

  const current = () => readings()[index()] ?? null;

  /** The reading to add for `text`: the shown one if it was parsed from `text`, else the answer of a parse. */
  const readingToAdd = async (text: string): Promise<QuickReading | null> => {
    if (isDebouncing()) return (await request(text))[0] ?? null;
    if (parsedText === text) return current();
    const inFlight = latestRequest?.text === text ? latestRequest.answer : request(text);
    return (await inFlight)[0] ?? null;
  };

  const commit = async () => {
    const text = input();
    if (adding || text.trim() === "") return;
    adding = true;
    try {
      // Whatever is typed from here on is not part of this add, and survives it.
      const reading = await readingToAdd(text);
      if (!reading) return;
      const added = await api.quickAdd(reading);
      if (input() === text) clear();
      onAdded(added.id, reading, added.warnings, added.undo_step);
    } catch (e) {
      // For text that has moved on, the error would be about something no longer on screen.
      if (input() === text) setError(normalizeError(e));
    } finally {
      adding = false;
    }
  };

  return {
    input,
    setInput,
    readings,
    current,
    index,
    error,
    cycle: (step) => {
      const n = readings().length;
      if (n > 1) setIndex((i) => (i + step + n) % n);
    },
    select: (at) => {
      if (at >= 0 && at < readings().length) setIndex(at);
    },
    commit,
    clear,
  };
}
