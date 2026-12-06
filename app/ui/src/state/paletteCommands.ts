/**
 * The plugin commands in the search palette (design 2d, D57 in
 * `docs/decisions.md`, on top of the commands of D55): which ones are
 * offered (see `lib/paletteCommands`), what the active one would do (the
 * preview) and running it. `state/search` lists the commands and decides which
 * one is active; this module follows that one.
 *
 * ## Preview
 *
 * {@link PaletteCommands.follow} is told which command is active.
 *
 * - A preview is asked for after the arrows rest ({@link PREVIEW_DEBOUNCE_MS}),
 *   so passing over commands does not call the plugins.
 * - Answers are kept while the palette is open, by command and target: going
 *   back to a command shows its answer at once. {@link PaletteCommands.reset}
 *   (the palette closing) and every run drop them, since their token and the
 *   data they saw are old by then.
 * - An answer shows only if its command is still the one followed; a late one
 *   for another command is kept for later but not shown.
 * - The plugin declining (`invalid`, D55) is the refusal, with its message. Any
 *   other failure is an error, which is shown but not kept, so the next visit
 *   asks again.
 *
 * ## Run
 *
 * Enter runs the command with the token of its preview, asking for the preview
 * first if it has not come yet; a refused or failed preview is not run. The
 * run is queued behind the detail panel's pending actions. On success the
 * palette closes, the screen is brought up to date and a toast names the
 * command; if the plugin was asked again (`rerun`) and now says something else
 * than the preview did, the toast carries the new summary, and it never claims
 * more than that. On failure the palette stays and shows the message until the
 * active command or the query changes. Runs of one session do not overlap
 * ({@link PaletteCommands.running}).
 *
 * A run belongs to the palette session it started in ({@link PaletteCommands.reset}
 * ends a session). If the palette closed before the command was sent, nothing
 * is sent; if it closed after, the palette (which may have been opened again,
 * and shows no run going on) is left alone and the outcome is a toast either way.
 *
 * Tab ({@link PaletteCommands.previewNow}) asks for the preview of the active
 * command at once, without the pause.
 *
 * @module
 */
import type { Accessor } from "solid-js";
import { createSignal, onCleanup } from "solid-js";
import { type Api, type CommandPreview, type CommandRun, type Plugin, normalizeError } from "../lib/api";
import type { DateString } from "../lib/dates";
import { type PaletteCommand, matchCommands, offeredCommands } from "../lib/paletteCommands";
import { type ChangeToasts, announceChange } from "./toasts";

/** Delay between the active command settling and the preview request. */
export const PREVIEW_DEBOUNCE_MS = 150;

/** What the active command's line says while it runs. */
export const RUNNING_TEXT = "Running…";

/** What the preview pane shows for the active command. */
export type CommandView =
  | { status: "none" }
  | { status: "loading" }
  | { status: "ready"; summary: string; details: string[] }
  | { status: "refused"; message: string }
  | { status: "error"; message: string };

/** What the palette needs of its commands: the list for a query and running one. */
export interface CommandSource {
  /** The commands `query` finds in what is on screen; reactive. */
  list: (query: string) => PaletteCommand[];
  /** Run the command (with its preview's token). Does not reject; failures are shown. */
  run: (command: PaletteCommand) => void;
}

/** The commands of the palette. */
export interface PaletteCommands extends CommandSource {
  /** What the preview shows. */
  view: Accessor<CommandView>;
  /** The message of the latest failed run, or `null`; cleared when the active command changes (see {@link PaletteCommands.clearError}). */
  error: Accessor<string | null>;
  /** Whether a command is being run for the palette as it is now; a run left over from a palette that closed does not count. */
  running: Accessor<boolean>;
  /** The line for the active command: "Running…" while one runs, else the preview's summary; `null` when there is none (loading, refused, failed). */
  summary: Accessor<string | null>;
  /** The command that is active (or `null`): its preview is prepared and shown. */
  follow: (command: PaletteCommand | null) => void;
  /** Ask for the preview of the followed command now, without the pause; resolves once it is shown. */
  previewNow: () => Promise<void>;
  /** Drop the message of a failed run (the query changed). */
  clearError: () => void;
  /** The palette closed: end the session, forget the previews, the pending request and the message. */
  reset: () => void;
}

/** What {@link createPaletteCommands} needs from the rest of the app. */
export interface PaletteCommandDeps {
  /** The plugins, for their commands. */
  plugins: Accessor<Plugin[]>;
  /** The occurrence selected in the detail panel. */
  selection: Accessor<{ itemId: string; date: DateString } | null>;
  /** The day in view. */
  day: Accessor<DateString>;
  /** Close the palette. */
  close: () => void;
  /** Run a task on the detail panel's queue (see `Detail.exclusive`). */
  exclusive: <T>(task: () => Promise<T>) => Promise<T>;
  /** Bring the screen up to date after a command wrote. */
  afterRun: () => void;
  /** Where the outcome is announced; a command that changed something comes with Undo where the app provides it. */
  toasts: ChangeToasts;
}

/** What asking a plugin for a command's preview came to. */
type Outcome =
  | { kind: "ready"; preview: CommandPreview }
  | { kind: "refused"; message: string }
  | { kind: "error"; message: string };

/** What the preview shows for `outcome`. */
function viewOf(outcome: Outcome): CommandView {
  if (outcome.kind === "ready") {
    return { status: "ready", summary: outcome.preview.summary, details: outcome.preview.details };
  }
  return { status: outcome.kind === "refused" ? "refused" : "error", message: outcome.message };
}

/** Identifies a command together with its target: what a preview, and so its token, is for. */
const keyOf = (command: PaletteCommand): string => `${command.key} ${JSON.stringify(command.target)}`;

/** The toast after a command ran. A plugin that was asked again says nothing of a change unless its summary differs from the preview's. */
export function ranMessage(label: string, previewSummary: string, result: Pick<CommandRun, "summary" | "rerun">): string {
  if (result.rerun && result.summary !== previewSummary) return `Ran: ${label}. Now: ${result.summary}`;
  return `Ran: ${label}`;
}

/** The previews of one palette session: what was answered, and what is still on its way. */
interface PreviewCache {
  /** The answer kept for `command`, if there is one. */
  kept: (command: PaletteCommand) => Outcome | undefined;
  /** The preview of `command`: kept, on its way, or asked for now. */
  load: (command: PaletteCommand) => Promise<Outcome>;
  /** Drop what was kept and what is on its way: the data and the token they saw are old. */
  forget: () => void;
}

/** Create the {@link PreviewCache}. A refusal is kept, any other failure is not, so the next visit asks again. */
function createPreviewCache(api: Api): PreviewCache {
  const kept = new Map<string, Outcome>();
  const asked = new Map<string, Promise<Outcome>>();
  /** Bumped when the kept answers become old, so answers still on their way are not kept. */
  let epoch = 0;
  return {
    kept: (command) => kept.get(keyOf(command)),
    load: (command) => {
      const key = keyOf(command);
      const have = kept.get(key);
      if (have) return Promise.resolve(have);
      const pending = asked.get(key);
      if (pending) return pending;
      const mine = epoch;
      const request = api.previewCommand(command.plugin, command.id, command.target).then(
        (answer): Outcome => ({ kind: "ready", preview: answer }),
        (e: unknown): Outcome => {
          const failure = normalizeError(e);
          return { kind: failure.code === "invalid" ? "refused" : "error", message: failure.message };
        },
      );
      asked.set(key, request);
      void request.then((outcome) => {
        if (mine !== epoch) return;
        asked.delete(key);
        if (outcome.kind !== "error") kept.set(key, outcome);
      });
      return request;
    },
    forget: () => {
      epoch++;
      kept.clear();
      asked.clear();
    },
  };
}

/** Create the palette's commands. Call it inside a reactive owner: disposal cancels the pending preview. */
export function createPaletteCommands(api: Api, deps: PaletteCommandDeps): PaletteCommands {
  const [view, setView] = createSignal<CommandView>({ status: "none" });
  const [error, setError] = createSignal<string | null>(null);
  /** Counts the palette's sessions: a run of an earlier one does not touch the palette. */
  const [session, setSession] = createSignal(0);
  /** The session of the run that is going on, or `null`. */
  const [runningIn, setRunningIn] = createSignal<number | null>(null);
  const previews = createPreviewCache(api);
  let followed: PaletteCommand | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** Bumped by every `follow`: a late answer is shown only for the command followed when it was asked for. */
  let following = 0;
  onCleanup(() => {
    if (timer !== undefined) clearTimeout(timer);
    following++;
  });

  /** Whether a command is being run for the palette as it is now: one that was started before it closed does not count. */
  const running = () => runningIn() === session();
  const isFollowed = (command: PaletteCommand) => followed !== null && keyOf(followed) === keyOf(command);
  const cancelTimer = () => {
    if (timer !== undefined) clearTimeout(timer);
    timer = undefined;
  };

  /** Show the preview of the followed command: at once if it is kept (or `now`), else after the pause. Resolves once it is shown (or no longer wanted). */
  const showFollowed = (now = false): Promise<void> => {
    cancelTimer();
    const command = followed;
    const mine = ++following;
    if (!command) {
      setView({ status: "none" });
      return Promise.resolve();
    }
    const have = previews.kept(command);
    if (have) {
      setView(viewOf(have));
      return Promise.resolve();
    }
    setView({ status: "loading" });
    const load = () =>
      previews.load(command).then((outcome) => {
        if (mine === following) setView(viewOf(outcome));
      });
    if (now) return load();
    timer = setTimeout(() => void load(), PREVIEW_DEBOUNCE_MS);
    return Promise.resolve();
  };

  /** Run `command` with the token of its preview; see the module overview for what happens on the way. */
  const run = async (command: PaletteCommand) => {
    if (running()) return;
    const mine = session();
    setRunningIn(mine);
    setError(null);
    try {
      // The pause of the active command's preview is left running: this may be another command (a click).
      const outcome = await previews.load(command);
      if (mine !== session()) return; // closed before anything was sent: the user gave up
      if (isFollowed(command)) setView(viewOf(outcome));
      if (outcome.kind !== "ready") return;
      const seen = outcome.preview;
      const result = await deps.exclusive(async () =>
        mine === session() ? api.runCommand(command.plugin, command.id, command.target, seen.token) : null,
      );
      if (result === null) return;
      previews.forget();
      if (mine === session()) deps.close();
      deps.afterRun();
      const message = ranMessage(command.label, seen.summary, result);
      // The edits are one step; a command whose edits changed nothing recorded none (`undo_step` is null) and has no Undo.
      announceChange(deps.toasts, message, result.undo_step);
    } catch (e) {
      previews.forget();
      const message = normalizeError(e).message;
      if (mine === session()) {
        setError(message);
        if (followed) void showFollowed();
      } else {
        deps.toasts.show(`Could not run "${command.label}": ${message}`, "danger");
      }
    } finally {
      // A newer session may have started its own run meanwhile; that one's mark stays.
      if (runningIn() === mine) setRunningIn(null);
    }
  };

  return {
    list: (query) => matchCommands(offeredCommands(deps.plugins(), { selection: deps.selection(), day: deps.day() }), query),
    run: (command) => void run(command),
    view,
    error,
    running,
    summary: () => {
      if (running()) return RUNNING_TEXT;
      const shown = view();
      return shown.status === "ready" ? shown.summary : null;
    },
    follow: (command) => {
      // The same command again (the list was rebuilt as the query changed) keeps what is shown.
      if (command && isFollowed(command)) {
        followed = command;
        return;
      }
      followed = command;
      setError(null);
      void showFollowed();
    },
    previewNow: () => showFollowed(true),
    clearError: () => setError(null),
    reset: () => {
      cancelTimer();
      following++;
      setSession((n) => n + 1);
      followed = null;
      previews.forget();
      setView({ status: "none" });
      setError(null);
    },
  };
}
