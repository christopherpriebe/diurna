/**
 * State of the search palette: whether it is open, the query, its hits and
 * the active one.
 *
 * Typing does not search at once. {@link Search.setQuery} stores the text and
 * (re)starts a debounce timer ({@link SEARCH_DEBOUNCE_MS}); when it fires,
 * `api.search` is asked for the trimmed text. Opening the palette searches at
 * once for the text it still holds (the prototype's `openSearch`). Same
 * pattern as the quick-add line:
 *
 * - `generation` is bumped by everything that makes an in-flight answer
 *   obsolete (new text, a new request, closing, disposal). A request shows its
 *   answer only if its number is still current, so a slow answer for older
 *   text never replaces a newer one.
 * - `answered` is the trimmed query the shown hits are the answer for (`""`
 *   for an empty query, which needs no request). While a newer query waits for
 *   its answer the old hits stay on screen, but no "Nothing matches" message
 *   is shown, since that would be about other text.
 * - An empty query clears the hits at once and cancels any pending request.
 *
 * ## Commands
 *
 * With a {@link CommandSource} the plugin commands the query finds (D57 in
 * `docs/decisions.md`) are listed *before* the hits (design 2d). They are found at once, without a request, and
 * share the index space of the active entry: `0 .. commands.length - 1` are the
 * commands, the hits follow. A new query makes the first entry active; the answer
 * to a search moves the active entry to the first hit only if it was on a hit.
 * Enter on a typed query therefore runs the first matching command, and opens
 * the first hit only when no command matches.
 *
 * ## Go to a date
 *
 * With a {@link JumpSource}, a query that is wholly a date ("dec 3", see
 * `lib/jumpDate`) puts one more entry, "Go to <date>" (D88), at index `0`,
 * before the commands. It is found at once like the commands, and the active
 * entry starts on it, so Enter on a typed date goes there; choosing it closes
 * the palette (focus goes back to where it was) and selects the date. The
 * commands and hits follow in the same index space, shifted by one.
 *
 * ## Copy a day, a week or a range of days
 *
 * With a {@link CopySource}, a query like "copy to fri" or "copy mon-wed to next mon" (`lib/copyDays`, D96, D124)
 * puts a "Copy Wed, Oct 14 to Fri, Oct 16" entry in the same first place: a
 * query is a date or a copy, never both, so it takes the place of "Go to".
 * Choosing it closes the palette and hands the offer to the source.
 *
 * ## A capped answer
 *
 * The backend answers with at most 200 hits and the total (D128). When some were left out, {@link Search.more} says how many, and the palette
 * shows "N more — keep typing" after the hits. That line is text, not an entry: the index space, Enter and the arrow keys are those of the
 * hits that came.
 *
 * ## Proposals and places
 *
 * After the hits come two more kinds of entry, found at once like the commands
 * and in the same index space ({@link Search.proposalsAt} and
 * {@link Search.placesAt} say where each starts). With a {@link ProposalSource}
 * the ghost proposals whose title holds the query (D114, design 2d) are listed
 * under "Proposals"; choosing one closes the palette and has the source show it.
 * With a {@link PlaceSource} the places of `lib/places` the query finds (D115,
 * the design's "Go to" group: Settings sections, Today, the views) follow them.
 * Neither is found for a query of one character, so Enter on one typed letter
 * means the first hit. Enter before the answer for the typed text has come
 * means the first entry after the commands: a hit when the answer has one, else
 * a proposal or place; but if an entry was moved to (the arrow keys, a hover),
 * Enter opens that entry at once, without waiting for the answer. A proposal or place that was moved to (the arrow keys, a
 * hover) stays the active entry when the answer arrives with hits before it and
 * when the plugins' proposals change under the open palette (it stays on its own
 * key; if it is gone the active entry is clamped to the last one); the default
 * first entry gives way to the first hit.
 *
 * @module
 */
import { type Accessor, batch, createComputed, createMemo, createSignal, onCleanup, untrack } from "solid-js";
import { type Api, type Plugin, type Proposal, type SearchHit, type SearchPage, normalizeError } from "../lib/api";
import { type CopyOffer, copyOffer } from "../lib/copyDays";
import { type DateString, formatDayTitle } from "../lib/dates";
import { focusCalendar } from "../lib/focus";
import { parseJumpDate } from "../lib/jumpDate";
import type { PaletteCommand } from "../lib/paletteCommands";
import { type Place, matchPlaces, placeKey, placeMessage, pluginPlaces } from "../lib/places";
import { type ProposalMatch, matchProposals } from "../lib/searchRows";
import type { ViewMode } from "../lib/view";
import type { CommandSource } from "./paletteCommands";

/** The answer for an empty query or a failed request. */
const NO_HITS: SearchPage = { hits: [], total: 0 };

/** Delay between the last keystroke and the search request. */
export const SEARCH_DEBOUNCE_MS = 100;

/** Shown while the query is empty. */
export const SEARCH_PROMPT = "Search titles, notes and todos.";

/** Shown while the query is empty and plugin commands are on offer. */
export const SEARCH_COMMANDS_PROMPT = "Search titles, notes and todos, or run a command.";

/** What the palette needs to offer "Go to <date>" for a typed date. */
export interface JumpSource {
  /** Today, which the year-less and relative forms ("dec 3", "fri") are read against. */
  today: Accessor<DateString>;
  /** Select `date` in the calendar. */
  go: (date: DateString) => void;
  /** Say politely what was done ("Showing Thu, Dec 3, 2026", a toast); the screen shows it but a screen reader would not know (D109). */
  say?: (message: string) => void;
}

/** What the palette needs to offer "Copy <day or week> to <date>" for a typed query. */
export interface CopySource {
  /** Today, which the target date's relative forms are read against. */
  today: Accessor<DateString>;
  /** The mode shown, which decides between a day and a week when the query does not say. */
  mode: Accessor<ViewMode>;
  /** The selected date: the day to copy, or the one whose week is. */
  selected: Accessor<DateString>;
  /** Make the copy. The palette is closed already. With a promise, focus is placed when it settles, since the date moves then (D109). */
  run: (offer: CopyOffer) => Promise<unknown> | void;
}

/** What the palette needs to list the proposals a query finds (D114). */
export interface ProposalSource {
  /** The proposals to search: the ghosts the grid would draw (no standing ones, none of a background type), whatever their day; reactive. */
  list: Accessor<readonly Proposal[]>;
  /** Show the proposal: its day in the calendar, and its card. The palette is closed already. */
  open: (proposal: Proposal) => void;
}

/** What the palette needs to list the places a query finds and go to one (D115). */
export interface PlaceSource {
  /** Today, which the message after going to Today names. */
  today: Accessor<DateString>;
  /** Whether the single-character shortcuts work, which decides the key caps a row shows (D109). */
  singleKeys: Accessor<boolean>;
  /** The plugins that get a "<name> settings" place after the fixed ones (D115); none without it. */
  plugins?: Accessor<readonly Pick<Plugin, "id" | "name">[]>;
  /** Go to `place`. The palette is closed already. */
  go: (place: Place) => void;
  /** Say politely where it went (a toast); the screen shows it but a screen reader would not know (D109). */
  say?: (message: string) => void;
}

/** The sources of the entries that follow the hits. */
export interface TailSources {
  /** Without it no proposal is offered. */
  proposals?: ProposalSource;
  /** Without it no place is offered. */
  places?: PlaceSource;
}

/** Options of {@link Search.hide}. */
export interface HideOptions {
  /** Give focus back to where it was when the palette opened; defaults to `true`. */
  restoreFocus?: boolean;
}

/** Reactive state of the search palette. */
export interface Search {
  /** Whether the palette is shown. */
  open: Accessor<boolean>;
  /** Counts the calls of {@link Search.show}, also while it is open already; the palette selects and focuses its input when it changes. */
  shown: Accessor<number>;
  /** The text in the input. Kept while the palette is closed. */
  query: Accessor<string>;
  /** Replace the text; the search follows after a short pause. An empty text clears the hits at once. */
  setQuery: (text: string) => void;
  /** The hits of the latest answer, in the backend's order. At most the backend's cap (200, D128): see {@link Search.more}. */
  hits: Accessor<SearchHit[]>;
  /**
   * How many hits the latest answer left out (its total minus the hits shown, D128); `0` when none. The palette says "N more — keep typing" after the
   * hits. It is not an entry: it has no index, is never active and does not change {@link Search.proposalsAt} or the keys.
   */
  more: Accessor<number>;
  /** Whether any plugin command is on offer (for an empty query), so the palette can say it also runs commands. */
  canRunCommands: Accessor<boolean>;
  /** The plugin commands the query finds; they are listed before the hits. Empty without a command source. */
  commands: Accessor<PaletteCommand[]>;
  /** The date the query names, offered as the "Go to" entry at index `0`; `null` when the query is not a date or there is no {@link JumpSource}. */
  jump: Accessor<DateString | null>;
  /** The copy the query asks for, offered as the first entry like "Go to" (the two never both apply); `null` when the query is not one, it would copy onto itself, or there is no {@link CopySource}. */
  copy: Accessor<CopyOffer | null>;
  /** Whether the "Copy" entry is the active one. */
  copyActive: Accessor<boolean>;
  /** The proposals the query finds (D114), listed after the hits; empty without a {@link ProposalSource}. */
  proposals: Accessor<ProposalMatch[]>;
  /** The places the query finds (D115), listed after the proposals; empty without a {@link PlaceSource}. */
  places: Accessor<Place[]>;
  /** Index of the first proposal among the entries (also when there are none: where they would start). */
  proposalsAt: Accessor<number>;
  /** Index of the first place among the entries (also when there are none). */
  placesAt: Accessor<number>;
  /** The active proposal, or `null`. */
  activeProposal: Accessor<ProposalMatch | null>;
  /** The active place, or `null`. */
  activePlace: Accessor<Place | null>;
  /** Index of the active entry among the "Go to" or "Copy" entry, the commands, the hits, the proposals and the places; `0` when there are none. */
  active: Accessor<number>;
  /** Whether the "Go to" entry is the active one. */
  jumpActive: Accessor<boolean>;
  /** The active command, or `null` (a hit or the "Go to" entry is active, or nothing). */
  activeCommand: Accessor<PaletteCommand | null>;
  /** The active hit, or `null` (a command or the "Go to" entry is active, or nothing). */
  activeHit: Accessor<SearchHit | null>;
  /** Make the entry at `index` active, if there is one. */
  setActive: (index: number) => void;
  /** Move the active entry by `step`, stopping at the first and last (no wrap-around, as in the prototype). */
  move: (step: 1 | -1) => void;
  /**
   * The text to show instead of hits: the prompt for an empty query, "Nothing
   * matches “q”." once the answer for the query came back empty and no command
   * matches either, else `null`.
   */
  message: Accessor<string | null>;
  /** The message of the latest failed search, or `null`. */
  error: Accessor<string | null>;
  /** Ask the answered query again, if the palette is open and has an answer: the data changed under it (D106). Newer text keeps the generation rule, so an older answer never replaces the new one. */
  refresh: () => void;
  /** Open the palette and search for the text it holds. Remembers the focused element to give focus back to. */
  show: () => void;
  /** Close the palette and drop any pending search. */
  hide: (options?: HideOptions) => void;
  /**
   * Close the palette (without taking focus back) and hand the hit at `index`
   * to `onPick`; ignored when there is none. Without an `index` (Enter) it is
   * the active entry. A command is run instead (the command closes the palette
   * itself, once it ran), and the "Go to" entry selects its date. If the shown hits are for older text than the query
   * (the debounce has not fired, or its answer has not come) the search for
   * the current text runs at once and the first hit of *that* answer is
   * picked, unless the user typed on or closed the palette meanwhile.
   */
  pick: (index?: number) => void;
}

/**
 * Create the search state. `onPick` receives the hit the user chose, after the
 * palette has closed. Call it inside a reactive owner: disposal cancels the
 * timer and drops late answers.
 */
export function createSearch(
  api: Api,
  onPick: (hit: SearchHit) => void,
  commandSource?: CommandSource,
  jumpSource?: JumpSource,
  copySource?: CopySource,
  tail: TailSources = {},
): Search {
  const [open, setOpen] = createSignal(false);
  const [shown, setShown] = createSignal(0);
  const [query, setQueryText] = createSignal("");
  const [hits, setHits] = createSignal<SearchHit[]>([]);
  const [more, setMore] = createSignal(0);
  const [answered, setAnswered] = createSignal("");
  const [active, setActiveIndex] = createSignal(0);
  /** Whether the active entry was chosen (arrow keys, a hover) since the text last changed, rather than being the default first entry. */
  let chosen = false;
  const [error, setError] = createSignal<string | null>(null);
  const commands = createMemo(() => commandSource?.list(query()) ?? []);
  const canRunCommands = createMemo(() => (commandSource?.list("").length ?? 0) > 0);
  const jump = createMemo(() => (jumpSource ? parseJumpDate(query(), jumpSource.today()) : null));
  // A text is a date or a copy, never both (the two readers take different words); if one ever read both, the date wins, so that the
  // list has one lead entry and `offset` is right.
  const copy = createMemo(() => (copySource && !jump() ? copyOffer(query(), copySource.today(), copySource.mode(), copySource.selected()) : null));
  /** The keys of the entries before the hits: the "Go to" or "Copy" entry, then the commands. */
  const lead = createMemo(() => [
    ...(jump() ? [`jump:${jump()}`] : []),
    ...(copy() ? [`copy:${copy()?.from}:${copy()?.through ?? ""}:${copy()?.to}:${copy()?.days}`] : []),
    ...commands().map((c) => c.key),
  ]);
  /** How many entries come before the commands: the "Go to" or "Copy" entry, if any. */
  const offset = () => (jump() || copy() ? 1 : 0);
  const proposals = createMemo(() => (tail.proposals ? matchProposals(tail.proposals.list(), query()) : []));
  const places = createMemo(() => (tail.places ? matchPlaces(query(), pluginPlaces(tail.places.plugins?.() ?? [])) : []));
  const proposalsAt = () => lead().length + hits().length;
  const placesAt = () => proposalsAt() + proposals().length;
  const total = () => placesAt() + places().length;
  /** The keys of the entries after the hits: the proposals (by context id), then the places (by label). Equal while the same entries are listed. */
  const tailKeys = createMemo(
    () => [...proposals().map((m) => `proposal:${m.proposal.context_id}`), ...places().map((p) => `place:${placeKey(p)}`)],
    [] as string[],
    { equals: (a, b) => a.length === b.length && a.every((key, i) => key === b[i]) },
  );
  // The list is rebuilt when plugins or the selection change, and as the query changes: the active entry before the hits stays on its own key
  // (the first entry if it is gone), and an active hit keeps its place after them.
  createComputed((before: string[]) => {
    const now = lead();
    const at = untrack(active);
    const kept = before[at];
    if (kept !== undefined) setActiveIndex(Math.max(0, now.indexOf(kept)));
    else if (at >= before.length) setActiveIndex(now.length + at - before.length);
    return now;
  }, lead());
  // The proposals come and go with the plugins' refreshes while the palette is open: an active proposal or place stays on its own key, and
  // if it is gone the active entry is clamped to the last one, so that it always names a row.
  createComputed((before: string[]) => {
    const now = tailKeys();
    untrack(() => {
      const start = proposalsAt();
      const at = active();
      if (at < start) return;
      const kept = before[at - start];
      const moved = chosen && kept !== undefined ? now.indexOf(kept) : -1;
      if (moved >= 0) setActiveIndex(start + moved);
      else setActiveIndex(Math.max(0, Math.min(at, total() - 1)));
    });
    return now;
  }, tailKeys());
  let timer: ReturnType<typeof setTimeout> | undefined;
  let generation = 0;
  let opener: HTMLElement | null = null;
  /** The latest request: lets Enter wait for it instead of asking again for the same text. */
  let latest: { text: string; generation: number; answer: Promise<boolean> } | null = null;

  const cancelTimer = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };
  onCleanup(() => {
    cancelTimer();
    generation++;
  });

  /** Show the outcome of searching for `text`. */
  const showAnswer = (text: string, answer: SearchPage, failure: string | null) =>
    batch(() => {
      const found = answer.hits;
      const before = { hits: hits().length, tailAt: proposalsAt() };
      setHits(found);
      setMore(Math.max(0, answer.total - found.length));
      setAnswered(text);
      // Commands came first; the active one stays unless it was on a hit, which gives way to the first new hit. A proposal or place (known
      // at once) stays active, moving with the hits that came or went before it.
      setActiveIndex((now) => {
        const cmds = lead().length;
        if (now < cmds) return now;
        if (chosen && now >= before.tailAt && now < before.tailAt + proposals().length + places().length) return now + found.length - before.hits;
        return Math.max(0, Math.min(cmds, cmds + found.length + proposals().length + places().length - 1));
      });
      setError(failure);
    });

  /** Search for `text` now (trimmed); an empty text needs no request. Resolves to whether its answer was shown (nothing newer came first). */
  const run = (text: string): Promise<boolean> => {
    cancelTimer();
    const mine = ++generation;
    const trimmed = text.trim();
    if (trimmed === "") {
      showAnswer("", NO_HITS, null);
      return Promise.resolve(true);
    }
    const answer = api.search(trimmed).then(
      (found) => {
        if (mine !== generation) return false;
        showAnswer(trimmed, found, null);
        return true;
      },
      (e: unknown) => {
        if (mine !== generation) return false;
        showAnswer(trimmed, NO_HITS, normalizeError(e).message);
        return true;
      },
    );
    latest = { text: trimmed, generation: mine, answer };
    return answer;
  };

  const pickHit = (index: number) => {
    const hit = hits()[index];
    if (!hit) return;
    hide({ restoreFocus: false });
    onPick(hit);
  };
  /**
   * Give focus back after the palette closed for a jump or a copy (D109): the date changes, so the element that opened the
   * palette may be a grid item that is gone from the new week. Focus returns to it only if it is still in the page, else the
   * calendar takes it, so keyboard focus is never left on the page itself. Not if the user has put focus somewhere else
   * meanwhile.
   */
  const restoreAfterMove = (back: HTMLElement | null) => {
    const at = document.activeElement;
    if (at && at !== document.body && at !== document.documentElement && at.isConnected) return;
    if (back?.isConnected) back.focus();
    else focusCalendar();
  };
  const pickJump = () => {
    const date = jump();
    if (!date) return;
    const back = opener;
    // The date first, then the focus: hiding first would send focus to an opener that the new date takes off the grid.
    hide({ restoreFocus: false });
    jumpSource?.go(date);
    jumpSource?.say?.(`Showing ${formatDayTitle(date)}`);
    restoreAfterMove(back);
  };
  const pickCopy = () => {
    const offer = copy();
    if (!offer) return;
    const back = opener;
    hide({ restoreFocus: false });
    const done = copySource?.run(offer);
    if (done) void done.then(() => restoreAfterMove(back), () => restoreAfterMove(back));
    else restoreAfterMove(back);
  };
  const pickProposal = (index: number) => {
    const match = proposals()[index];
    if (!match) return;
    const back = opener;
    hide({ restoreFocus: false });
    tail.proposals?.open(match.proposal);
    restoreAfterMove(back);
  };
  const pickPlace = (index: number) => {
    const place = places()[index];
    if (!place || !tail.places) return;
    const back = opener;
    hide({ restoreFocus: false });
    tail.places.go(place);
    const message = placeMessage(place, tail.places.today());
    if (message) tail.places.say?.(message);
    // Settings takes focus itself; for Today and the views it goes back, or to the calendar if the opener left the page.
    if (place.target.kind !== "settings") restoreAfterMove(back);
  };
  const pickAt = (index: number) => {
    if (offset() === 1 && index === 0) return jump() ? pickJump() : pickCopy();
    const command = commands()[index - offset()];
    if (command) return commandSource?.run(command);
    if (index >= placesAt()) return pickPlace(index - placesAt());
    if (index >= proposalsAt()) return pickProposal(index - proposalsAt());
    pickHit(index - lead().length);
  };

  const setQuery = (text: string) => {
    chosen = false;
    setQueryText(text);
    setActiveIndex(0);
    if (text.trim() === "") {
      void run(text);
      return;
    }
    generation++; // an answer for the older text must not replace what comes next
    cancelTimer();
    timer = setTimeout(() => run(query()), SEARCH_DEBOUNCE_MS);
  };

  const setActive = (index: number) => {
    if (index < 0 || index >= total()) return;
    chosen = true;
    setActiveIndex(index);
  };

  const hide = ({ restoreFocus = true }: HideOptions = {}) => {
    if (!open()) return;
    cancelTimer();
    generation++;
    setOpen(false);
    const back = opener;
    opener = null;
    if (restoreFocus && back?.isConnected) back.focus();
  };

  return {
    open,
    shown,
    query,
    setQuery,
    hits,
    more,
    canRunCommands,
    commands,
    jump,
    copy,
    proposals,
    places,
    proposalsAt,
    placesAt,
    activeProposal: () => proposals()[active() - proposalsAt()] ?? null,
    activePlace: () => places()[active() - placesAt()] ?? null,
    active,
    jumpActive: () => jump() !== null && active() === 0,
    copyActive: () => jump() === null && copy() !== null && active() === 0,
    activeCommand: () => commands()[active() - offset()] ?? null,
    activeHit: () => hits()[active() - lead().length] ?? null,
    setActive,
    move: (step) => setActive(Math.min(total() - 1, Math.max(0, active() + step))),
    message: () => {
      const text = query().trim();
      if (text === "") return canRunCommands() ? SEARCH_COMMANDS_PROMPT : SEARCH_PROMPT;
      if (answered() === text && total() === 0 && error() === null) return `Nothing matches “${text}”.`;
      return null;
    },
    error,
    refresh: () => {
      if (open() && answered() !== "") void run(query());
    },
    show: () => {
      if (!open()) {
        opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
        setOpen(true);
        chosen = false;
        setActiveIndex(0);
      }
      setShown((n) => n + 1);
      run(query());
    },
    hide,
    pick: (index) => {
      if (index !== undefined) return pickAt(index);
      const text = query().trim();
      if (active() < lead().length || text === "" || answered() === text || chosen) return pickAt(active());
      // The hits on screen are for older text and nothing was moved to: Enter means the first entry after the commands for what is typed (a hit,
      // if the answer has one).
      const inFlight = latest?.text === text && latest.generation === generation ? latest.answer : run(text);
      void inFlight.then((shownNow) => {
        if (shownNow && open()) pickAt(lead().length);
      });
    },
  };
}
