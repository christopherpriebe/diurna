/**
 * The state of the whole application, wired together. `App` is left with the
 * layout, the DOM refs and the keyboard map; the pieces below it live in their
 * own modules and this one only connects them:
 *
 * - `view` (mode and selected date) decides the range, `data` loads the
 *   occurrences of its data range (the whole week in the day view, D81), and `detail` (the panel) reloads them after each action.
 * - A change of the calendar can move or unlink a todo (a block skipped or
 *   deleted, moved to another day), so {@link AppState.calendar} reloads the
 *   range *and* the todo lists; every writer of the calendar goes through it.
 * - The sidebar's "This week" stats follow the selected week (`weekData`).
 * - The block loads (`blockLoads`: `2/5` on a block's box, "Todos in blocks" in
 *   the stats) follow the visible range and the todo reloads. The stats keep
 *   the last week whose loads they have until the new week's loads are in.
 * - The todo drawer is a view of the sidebar in a narrow window.
 * - Proposals (ghosts, standing nights) have their own card instead of the
 *   panel: selecting one opens it, and opening either closes the other.
 * - A write by another process (the command line) arrives as `data:changed`: `outside` reloads what is on screen as an undo
 *   does, and takes the Undo buttons off the toasts (D106).
 * - Search picks open an occurrence (or the todos). Undo waits for the todo
 *   writes and the panel's actions, then reloads the calendar, the todos and
 *   the panel (see `undo`); it reports through `toasts`.
 *
 * @module
 */
import { type Accessor, batch, createEffect, createMemo, on } from "solid-js";
import { type Api, type Proposal, type QuickReading, type SearchHit, normalizeError } from "../lib/api";
import { type BlockTally, tallyOf } from "../lib/blockTally";
import { type CopyOffer, copiedMessage } from "../lib/copyDays";
import { type Clock, type DateString, type Minutes, addDays, dateOf } from "../lib/dates";
import { focusIsLost, focusOccurrence, focusTodo } from "../lib/focus";
import type { Place, SettingsPlaceSection } from "../lib/places";
import { ghostProposals } from "../lib/proposals";
import { type KindLabels, kindLabels } from "../lib/quickSummary";
import { readingCoversDay } from "../lib/preview";
import { type RunningPill, runningPill, timerStoppedMessage } from "../lib/running";
import { isProposalId } from "../lib/standing";
import { coversWeek } from "../lib/view";
import { type WeekStats, weekStats } from "../lib/weekStats";
import { createBlockLoads } from "./blockLoads";
import { type BlockTodoList, createBlockTodoList } from "./blockTodos";
import { type Collections, createCollections } from "./collections";
import { type Detail, createDetail } from "./detail";
import { type GridDrop, createGridEdit } from "./gridEdit";
import { type Drawer, createDrawer } from "./drawer";
import { type GridView, createGridView } from "./gridView";
import { type HideStale, createHideStale } from "./hideStale";
import { type ItemKeys, createItemKeys } from "./itemKeys";
import { type Presets, createPresets } from "./overheadPresets";
import { type PluginEvents, type PluginView, createPluginView } from "./plugins";
import { createMinuteClock } from "./minuteClock";
import { type DataEvents, createOutsideChanges } from "./outsideChanges";
import { createNarrow } from "./narrow";
import { createNights } from "./nights";
import { type Proposals, createProposals } from "./proposals";
import { type PaletteCommands, createPaletteCommands } from "./paletteCommands";
import { type QuickAdd, createQuickAdd } from "./quickAdd";
import { type RangeData, createRangeData } from "./rangeData";
import { type Search, createSearch } from "./search";
import { type SlashCommands, createSlashCommands } from "./slashCommands";
import { type Settings, createSettings } from "./settings";
import { type ChangeToasts, type Toasts, announceChange, createToasts } from "./toasts";
import { type Todos, createTodos } from "./todos";
import { type ShortcutPrefs, createShortcutPrefs } from "./shortcutPrefs";
import { createUndo } from "./undo";
import { type ViewState, createViewState } from "./view";
import { type WeekData, createWeekOccurrences } from "./weekOccurrences";

/** Everything `App` shows and acts on. */
export interface AppState {
  /** Mode, selected date and the visible range. */
  view: ViewState;
  /** The grid's zoom level and visible hours (D94), kept on this machine. */
  grid: GridView;
  /** The keyboard preference: whether the single-character shortcuts act (D109), kept on this machine. */
  shortcuts: ShortcutPrefs;
  /** The occurrences of the data range (`view.dataRange`: the visible range, or the whole week in the day view, D81). */
  data: RangeData;
  /** The item detail panel. */
  detail: Detail;
  /** The keyboard actions on the item the panel shows: timer, delete, move and resize (D92). */
  itemKeys: ItemKeys;
  /** The sidebar's todo lists. */
  todos: Todos;
  /** The todos of the block shown in the panel. */
  blockTodos: BlockTodoList;
  /** The narrow window's todo drawer. */
  drawer: Drawer;
  /** The command line. */
  quickAdd: QuickAdd;
  /** The slash commands of the command line, kept in step with the plugins. */
  slash: SlashCommands;
  /** The item type labels of the registry (plugin manifests and slash commands). */
  kinds: Accessor<KindLabels>;
  /** The display names of the plugins, by id, for the command list. */
  pluginNames: Accessor<ReadonlyMap<string, string>>;
  /** The search palette. */
  search: Search;
  /** The plugin commands in the palette: the preview of the active one and running it. */
  commands: PaletteCommands;
  /** The messages at the bottom right. */
  toasts: Toasts;
  /** The plugins' overhead, sleep and warnings for the visible range. */
  plugins: PluginView;
  /** The overhead presets of the detail panel. */
  presets: Presets;
  /** The entries of the plugin collections: the editor in Settings and the `ref` pickers. */
  collections: Collections;
  /** The Settings screen. */
  settings: Settings;
  /** Which plugins' stale proposals are hidden from the calendar. */
  hideStale: HideStale;
  /** The ghost proposals on screen, the open proposal card and its actions. */
  proposals: Proposals;
  /**
   * An item box was dragged on the grid and dropped (D101): one call to the backend for the move or resize, an Undo toast, the
   * panel follows the occurrence if it showed it. Resolves to whether the change was made.
   */
  dragItem: (drop: GridDrop) => Promise<boolean>;
  /** A selection on the grid: a proposal opens its card, anything else the detail panel. */
  select: (itemId: string, date: DateString) => void;
  /** `G` / `⇧G`: open the next / previous ghost (closing the panel). */
  stepProposal: (dir: 1 | -1) => void;
  /** `id@date` of what the grids highlight: the panel's occurrence, else the proposal whose card is open. */
  selectedKey: Accessor<string | null>;
  /** Open the search palette (closing the todo drawer first, as the palette is modal). */
  openSearch: () => void;
  /** `,` / ⌘,: open the Settings screen or leave it. Opening lets a field being edited commit and closes the search palette. */
  toggleSettings: () => void;
  /** What the toolbar's pill shows while a timer runs (aged by the minute clock), or `null`. */
  timerPill: Accessor<RunningPill | null>;
  /** The pill's click: show the running occurrence (moving the view to its day if it is not on screen) and open it in the panel. */
  openRunning: () => void;
  /**
   * The pill's Stop: stop the running timer as an exclusive step of the panel's action queue (after the actions
   * before it, holding back those after it, as an undo does), then reload the calendar and read the panel's item
   * again, so the pill, the grid and the panel agree. A refusal shows as a toast.
   */
  stopRunning: () => Promise<void>;
  /** Undo the latest change: ⌘Z. Reloads the screen and shows what was undone. */
  undo: () => Promise<void>;
  /** The current time, moving once a minute (and at once on focus and wake): the app's one minute clock, which `App` shares with the grids and the panel. */
  now: Accessor<Date>;
  /** The current date, which moves on at midnight. */
  today: Accessor<DateString>;
  /** The occurrences of the selected week and its Monday. */
  weekData: Accessor<WeekData>;
  /** The numbers of the sidebar's "This week" block, for {@link AppState.weekData}. */
  stats: Accessor<WeekStats>;
  /** What the grid adds to a task block's second line (`2/5`, `+2`), or `null` when there is nothing to say. */
  blockTally: (itemId: string, date: DateString) => BlockTally | null;
  /** A click on a scheduled todo's block: close the drawer, show the block's day (leaving the month view), open it, reset the scope and scroll the grid to the block's start (`startMin`, when known). */
  openTodoBlock: (itemId: string, date: DateString, startMin?: Minutes) => void;
  /**
   * Escape, after a focused field has let go: close the Settings screen, else the search palette, else
   * the drawer, else a proposal card (its edit form first), else the panel. Returns whether there was something to close.
   */
  closeTopmost: () => boolean;
}

/**
 * Create the application state. Call it inside a reactive owner (the root
 * component); `clock` drives the view's "today" and the running timer's minute.
 */
export function createAppState(api: Api, clock: Clock, pluginEvents?: PluginEvents, dataEvents?: DataEvents): AppState {
  const view = createViewState(clock, createNarrow());
  const hideStale = createHideStale();
  const grid = createGridView();
  const shortcuts = createShortcutPrefs();
  const toasts = createToasts();
  // Undo is created here so that the states below can announce their changes with an Undo button; what it reloads and waits for is built
  // further down, so its targets are read when an Undo runs and not now.
  const undo = createUndo(api, {
    reloadCalendar: () => reloadAfterWrite(),
    todosIdle: () => todos.idle(),
    exclusive: (task) => detail.exclusive(task),
    refreshPanel: () => detail.refresh(),
    outsideStep: () => outside.newestStep(),
    ownStep: (id) => outside.learn(id),
    toasts,
  });
  /** The toasts that changes report to: the plain ones, and `announce`, which offers Undo for the change just made. */
  let spoken = 0;
  const changeToasts: ChangeToasts = {
    show: (...args) => {
      spoken++;
      toasts.show(...args);
    },
    announce: (message, step, restores) => {
      spoken++;
      undo.announce(message, step, restores);
    },
    clearActions: toasts.clearActions,
    spoken: () => spoken,
  };
  const plugins = createPluginView(api, view.range, pluginEvents, hideStale.hidden, (message) => toasts.show(message, "danger"));
  const collections = createCollections(api, () => plugins.state().plugins);
  const slash = createSlashCommands(api, () => plugins.state().plugins);
  const kinds = createMemo(() => kindLabels(plugins.state().plugins, slash.list()));
  const pluginNames = createMemo(() => new Map(plugins.state().plugins.map((p) => [p.id, p.name])));
  const data = createRangeData(api, view.dataRange);
  const now = createMinuteClock(clock);
  const today = createMemo(() => dateOf(now()));
  // Past midnight a view that was on the old today follows to the new one; a view on any other date stays put.
  // Not deferred: `on` hands over no previous value to a deferred first run, and the first run (no previous day) does nothing.
  createEffect(
    on(today, (current, previous) => {
      if (previous !== undefined && view.selected() === previous) view.select(current);
    }),
  );
  const todos = createTodos(api, today, changeToasts, now);
  const settings = createSettings(api, plugins, hideStale, todos, grid);
  const calendar = {
    /** Reload the calendar and the todo lists; the promise settles when the calendar's data has landed. */
    reload: () => {
      const landed = data.reload();
      todos.reload();
      return landed;
    },
  };
  const nights = createNights({
    today,
    now,
    occurrences: data.occurrences,
    running: data.running,
    proposals: plugins.proposals,
    isBackground: plugins.isBackground,
  });
  const detail = createDetail(
    api,
    view,
    calendar,
    {
      previous: nights.previous,
      note: nights.note,
      timing: nights.timing,
      afterNow: nights.afterNow,
      acceptGhost: (proposal, actual) => proposals.acceptFor(proposal, actual),
    },
    changeToasts,
  );
  const itemKeys = createItemKeys(detail, today);
  const dragItem = createGridEdit(api, { detail, reload: calendar.reload, toasts: changeToasts });
  const presets = createPresets(api);
  const blockTodos = createBlockTodoList(api, todos, detail);
  const weekData = createWeekOccurrences(api, { selected: view.selected, range: view.dataRange }, data);
  const blockLoads = createBlockLoads(api, { range: view.dataRange, selected: view.selected }, todos.loads);
  let held: WeekStats | null = null;
  const stats = createMemo(() => {
    const { occurrences, week } = weekData();
    // The loads and the week's occurrences are read apart and arrive in either order: use the loads only when they were read for this week.
    const matching = coversWeek(blockLoads.loadedRange(), week);
    const result = weekStats(occurrences, week, data.running(), now().getTime(), matching ? blockLoads.between(week, addDays(week, 6)) : []);
    if (matching) return (held = result);
    // Until they arrive keep the whole last week that matched, so the new week's "Task blocks" never sits next to the old week's "Todos in blocks"
    // (as `createWeekOccurrences` keeps a whole week). If the read failed they are not coming: show the week without a todo row.
    if (held && !blockLoads.failed()) return held;
    held = null;
    return result;
  });
  const blockTally = (itemId: string, date: DateString) =>
    tallyOf(blockLoads.get(itemId, date), todos.proposedCount(itemId, date));
  const drawer = createDrawer(view.narrow);
  const proposals = createProposals(api, {
    plugins,
    nights,
    openStored: (itemId, date) => detail.open(itemId, date, { focus: false }),
    view,
    reload: calendar.reload,
    toasts: changeToasts,
  });
  // The panel and the proposal card share the right-hand side of the screen: opening one closes the other.
  createEffect(on(detail.selection, (selection) => selection && proposals.close(), { defer: true }));
  const select = (itemId: string, date: DateString) => {
    if (!isProposalId(itemId)) return detail.open(itemId, date);
    if (detail.selection()) detail.close();
    proposals.open(itemId);
  };
  const stepProposal = (dir: 1 | -1) => {
    if (proposals.visible().length === 0) return;
    if (detail.selection()) detail.close();
    proposals.step(dir);
  };

  // A new item shows up: move the view to its day, reload (once, with a range change), then select it.
  const onAdded = (itemId: string, reading: QuickReading, warnings: string[], undoStep: number | null) => {
    if (warnings.length > 0) toasts.show(warnings.join(". "));
    // A `/todo` line adds a todo to the inbox: no item to show, so the lists reload and a toast says where it went.
    if (reading.todo) {
      todos.reload();
      announceChange(changeToasts, `Added to the inbox: ${reading.todo.text}`, undoStep);
      return;
    }
    batch(() => {
      // A night filed under the previous date (D52) is also on the day the user is looking at: stay there.
      if (!readingCoversDay(reading, view.selected())) view.select(reading.date);
      calendar.reload();
    });
    detail.open(itemId, reading.date, { focus: false });
  };
  const quickAdd = createQuickAdd(api, view.selected, onAdded);

  const timerPill = createMemo(() => {
    const item = data.runningItem();
    const timer = data.running();
    return item && timer ? runningPill(item, timer, now().getTime()) : null;
  });
  const openRunning = () => {
    const timer = data.running();
    if (!timer) return;
    if (!view.days().includes(timer.date)) view.select(timer.date);
    detail.open(timer.itemId, timer.date);
  };
  const stopRunning = async () => {
    const timer = data.running();
    if (!timer) return;
    const title = data.runningItem()?.title ?? "timer";
    // The pill goes away with the timer, and the Stop button that has focus with it: remember that it had.
    const stopHadFocus = document.activeElement?.closest(".running-pill") != null;
    let landed: Promise<unknown> | void = undefined;
    try {
      await detail.exclusive(async () => {
        try {
          const stopped = await api.stopTimer(timer.itemId);
          // A step was recorded, so the Undo buttons of older toasts could only be refused (D87); the timer has none of its own.
          toasts.clearActions();
          toasts.show(timerStoppedMessage(title, stopped?.actual ?? null));
        } finally {
          // Also after a refusal (the timer may have stopped elsewhere): show what is stored.
          landed = calendar.reload();
          await detail.refresh();
        }
      });
    } catch (e) {
      toasts.show(normalizeError(e).message, "danger");
    }
    await landed;
    // Keyboard focus must not fall to the page when the pill is removed: to the stopped occurrence, else the toolbar's Search button (D109).
    if (stopHadFocus && focusIsLost()) {
      if (!focusOccurrence(timer.itemId, timer.date)) document.querySelector<HTMLElement>(".toolbar-search")?.focus();
    }
  };
  const openTodoBlock = (itemId: string, date: DateString, startMin?: Minutes) => {
    batch(() => {
      drawer.hide();
      view.select(date);
      if (view.mode() === "month") view.setMode("week"); // a narrow window shows the day for the week
    });
    detail.open(itemId, date);
    detail.setScope("this");
    // After the mode and date are set, so the grid that shows the day is there to scroll.
    if (startMin !== undefined) view.scrollToMinute(startMin);
  };

  // An item, or a todo on a block (its own, or its ancestor's: the nearest link), opens its occurrence; an unplaced todo shows the todos (the drawer, or its row) with its ancestors expanded.
  const pickHit = (hit: SearchHit) => {
    if (hit.type === "item") return openTodoBlock(hit.item_id, hit.date, hit.start_min);
    const id = hit.todo.id;
    const link = hit.todo.link;
    const block =
      hit.covered_by ?? (link && { item_id: link.item_id, date: link.date, block_start_min: hit.block_start_min ?? undefined });
    if (block) {
      blockTodos.reveal(id, { itemId: block.item_id, date: block.date });
      return openTodoBlock(block.item_id, block.date, block.block_start_min);
    }
    todos.reveal(id);
    if (view.narrow()) {
      drawer.show();
      // The drawer moves focus to its close button on the next frame; the todo follows it.
      requestAnimationFrame(() => focusTodo(id));
    } else focusTodo(id);
  };
  /** Reload what a write of settings, entries or plugin data can have changed (an undo or a plugin command); the same for both. */
  const reloadAfterWrite = () => {
    const landed = calendar.reload();
    // A setting write is an undo step too: the open form shows what is stored now.
    void settings.reloadSettings();
    // So is an entry of a collection: a picker must not offer one an undo removed.
    void collections.refresh();
    // An undo or a command can add proposals or change what the plugins compute from the data.
    void plugins.refresh();
    return landed;
  };
  const commands = createPaletteCommands(api, {
    plugins: () => plugins.state().plugins,
    selection: detail.selection,
    day: view.selected,
    close: () => search.hide(),
    exclusive: detail.exclusive,
    afterRun: () => {
      reloadAfterWrite();
      void detail.refresh();
    },
    toasts: changeToasts,
  });
  /** The palette's "Copy ... to ..." (D96, D124): copy as one undo step, move to the target, say what was made, with an Undo. */
  const copyDays = async (offer: CopyOffer) => {
    try {
      const done = offer.days === null ? await api.copyRange(offer.from, offer.through, offer.to) : await api.copyDays(offer.from, offer.to, offer.days);
      if (done.copied === 0) return toasts.show(copiedMessage(offer, 0));
      const landed = batch(() => {
        view.select(offer.to);
        return reloadAfterWrite();
      });
      announceChange(changeToasts, copiedMessage(offer, done.copied), done.undo_step);
      // The palette's focus goes back after the day or week has been shown, so it does not return to a box that the date took off the grid (D109).
      await landed;
    } catch (e) {
      toasts.show(normalizeError(e).message, "danger");
    }
  };
  /** What opening Settings does first: the calendar goes inert, so a draft in a field commits now, as when the field is left; the palette closes. */
  const prepareSettings = () => {
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    search.hide({ restoreFocus: false });
  };
  /** Open Settings on `section` (a "Go to" row of the palette, D115); from the open screen it only changes the section. */
  const showSettings = (section: SettingsPlaceSection) => {
    if (!settings.open()) prepareSettings();
    settings.setSection(section);
    if (!settings.open()) settings.show();
  };
  /** Go to a place of the palette (D115): a Settings section, a plugin's detail in Settings, today or a view. The palette is closed already. */
  const goToPlace = (place: Place) => {
    const target = place.target;
    if (target.kind === "settings") return showSettings(target.section);
    if (target.kind === "plugin") {
      settings.select(target.id);
      return showSettings("plugins");
    }
    if (target.kind === "today") return view.goToday();
    view.setMode(target.mode);
  };
  /** Show a proposal the palette found (D114): its day (a month view gives way to the week, as for a block), then its card. */
  const openProposal = (proposal: Proposal) => {
    batch(() => {
      drawer.hide();
      view.select(proposal.date);
      if (view.mode() === "month") view.setMode("week");
    });
    select(proposal.context_id, proposal.date);
    focusOccurrence(proposal.context_id, proposal.date);
  };
  const search = createSearch(
    api,
    pickHit,
    commands,
    { today, go: view.select, say: (message) => toasts.show(message) },
    { today, mode: view.mode, selected: view.selected, run: copyDays },
    {
      proposals: { list: () => ghostProposals(plugins.proposals(), plugins.isBackground), open: openProposal },
      places: { today, singleKeys: shortcuts.singleKeys, plugins: settings.ordered, go: goToPlace, say: (message) => toasts.show(message) },
    },
  );

  // The command line wrote to the database (D106): reload what is on screen, as after an undo. Created last, so everything it reloads exists.
  const outside = createOutsideChanges(
    {
      reload: reloadAfterWrite,
      refreshPanel: () => detail.refresh("outside"),
      refreshPresets: () => presets.refresh(),
      refreshSearch: search.refresh,
      clearActions: toasts.clearActions,
      todosIdle: () => todos.idle(),
      exclusive: (task) => detail.exclusive(task),
    },
    dataEvents,
    (message) => toasts.show(message, "danger"),
  );

  return {
    view,
    data,
    detail,
    itemKeys,
    todos,
    blockTodos,
    drawer,
    quickAdd,
    slash,
    kinds,
    pluginNames,
    search,
    commands,
    toasts,
    plugins,
    presets,
    collections,
    settings,
    hideStale,
    grid,
    shortcuts,
    proposals,
    dragItem,
    select,
    stepProposal,
    selectedKey: () => detail.selectedKey() ?? proposals.focusedKey(),
    openSearch: () => {
      drawer.hide();
      search.show();
    },
    toggleSettings: () => {
      if (!settings.open()) prepareSettings();
      settings.toggle();
    },
    timerPill,
    openRunning,
    stopRunning,
    undo: undo.run,
    now,
    today,
    weekData,
    stats,
    blockTally,
    openTodoBlock,
    closeTopmost: () => {
      // An open question ("Uninstall X?") is closed before the screen it is on.
      if (settings.open() && settings.manage.confirming() !== null) {
        settings.manage.cancelUninstall();
        return true;
      }
      if (settings.open()) {
        settings.hide();
        return true;
      }
      if (search.open()) {
        search.hide();
        return true;
      }
      if (drawer.open()) {
        drawer.hide();
        return true;
      }
      if (proposals.focused()) {
        if (proposals.editing()) proposals.cancelEdit();
        else proposals.close(true);
        return true;
      }
      if (!detail.selection()) return false;
      detail.close();
      return true;
    },
  };
}
