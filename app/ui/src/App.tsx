import { Show, createEffect, createSignal, on, onCleanup } from "solid-js";
import { CalendarView } from "./components/CalendarView";
import { CommandLine } from "./components/CommandLine";
import { DetailPanel } from "./components/DetailPanel";
import { ProposalCard } from "./components/ProposalCard";
import { ProposalStrip } from "./components/ProposalStrip";
import { SearchPalette } from "./components/SearchPalette";
import { SettingsScreen } from "./components/SettingsScreen";
import { Sidebar } from "./components/Sidebar";
import { ToastRegion } from "./components/ToastRegion";
import { Toolbar } from "./components/Toolbar";
import { type Api, type Span, createTauriApi } from "./lib/api";
import { conflictSpans, inFrame, sleepSpan, totalMinutes } from "./lib/conflict";
import { type Clock, type DateString, type Minutes, systemClock } from "./lib/dates";
import { degradedCount } from "./lib/pluginStatus";
import { pluginStatRows } from "./lib/pluginStats";
import { rangeWords } from "./lib/proposals";
import type { SlotSelection } from "./lib/itemDrag";
import { type Prefill, fillSlot, slotRangeWords, slotWords } from "./lib/quickPrefill";
import { standingNights } from "./lib/standing";
import { createAppState } from "./state/app";
import { MinuteClockContext } from "./state/minuteClock";
import { CollectionsContext } from "./state/collections";
import type { DataEvents } from "./state/outsideChanges";
import type { PluginEvents } from "./state/plugins";
import { useShortcuts } from "./state/shortcuts";

/** Props for {@link App}. All default to the real thing; tests inject fakes. */
export interface AppProps {
  /** The backend client. */
  api?: Api;
  /** Source of "now". */
  clock?: Clock;
  /** Subscription to the backend's `plugins:update` events; defaults to Tauri's. */
  pluginEvents?: PluginEvents;
  /** Subscription to the backend's `data:changed` events (a write by the command line, D106); defaults to Tauri's. */
  dataEvents?: DataEvents;
}

/**
 * Application shell: sidebar on the left; toolbar, the day, week or month view
 * and the command line stacked in the right-hand column. The state is created
 * by `createAppState`; this component lays it out, owns the DOM refs and maps
 * the global shortcuts onto it.
 *
 * Selecting an item (a click, or a new quick-add item) opens the detail panel
 * on the right; the grid beside it shrinks and highlights the item, and Escape
 * closes the panel. The command line previews its parse as a dashed box on
 * the day and week grids and, when it adds an item, moves the view to the
 * item's day and opens it without taking focus from the line. The sidebar's
 * todo lists reload with every change of the calendar; its "This week" stats
 * follow the selected week. A failed load shows a strip above the view and
 * leaves the rest usable.
 *
 * The Settings screen (the toolbar's Settings button, `,` or ⌘,) takes the
 * place of the calendar, which stays mounted (inert, hidden under it) so its
 * scroll position and unsaved edits survive; Escape returns to it and focus
 * goes back to the Settings button.
 *
 * The plugins' overhead, sleep bands and warnings come from `app.plugins`
 * (events from `props.pluginEvents`). Their ghost proposals are dashed boxes
 * on the grid with a strip under the toolbar; `G` opens one's card, where `A`
 * accepts, `E` edits and accepts, `X` dismisses, and `⇧A` accepts them all.
 * A planned night of sleep opens the same card.
 *
 * ⌘K, `f` and the Search button open the search palette over everything;
 * picking a hit shows its occurrence (or the todos). ⌘Z undoes the latest
 * change, outside text fields (and also while the narrow window's drawer is
 * open), and a toast says what was undone.
 *
 * `=` / `+` and `-` make the grid's hours taller and shorter, `0` resets them, and the toolbar has buttons for the same (D94);
 * Settings → General chooses the hours a day draws.
 *
 * With an item open in the panel, `S` starts or stops its timer, Delete or Backspace deletes it, Alt+↑ / ↓ move it
 * 15 minutes and Alt+⇧+↑ / ↓ change its end by 15 minutes (see `createItemKeys`, D92).
 *
 * While a timer runs, the toolbar shows a pill with its title and elapsed time
 * and a Stop button; the pill opens the running occurrence (D89).
 *
 * In a narrow window the sidebar is a drawer behind the toolbar's Todos
 * button, and Escape closes it before it closes the panel; the week view gives
 * way to the day view and the month view turns compact (see `createNarrow`).
 */
export function App(props: AppProps) {
  const api = props.api ?? createTauriApi();
  const clock = props.clock ?? systemClock;
  const app = createAppState(api, clock, props.pluginEvents, props.dataEvents);
  const { view, data, detail, todos, blockTodos, drawer, quickAdd, proposals, settings } = app;
  let commandInput: HTMLInputElement | undefined;
  let settingsButton: HTMLButtonElement | undefined;

  // Leaving Settings gives focus back to the button that opened it (unless the search palette took it).
  createEffect(
    on(
      settings.open,
      (open) => {
        if (!open && !app.search.open()) settingsButton?.focus();
      },
      { defer: true },
    ),
  );

  /** "Add work time": type the block line into quick-add and focus it (a modal drawer closes first). */
  const addWorkTime = (text: string) => {
    quickAdd.setInput(text);
    drawer.hide();
    commandInput?.focus();
  };

  /** Where the last click on an empty slot put its words in the line, so the next click replaces them (D90). */
  let slotPrefill: Prefill | null = null;

  /** The range a drag on an empty slot selected (D103): drawn on the grid until the line is submitted, emptied or left. */
  const [slotSelection, setSlotSelection] = createSignal<SlotSelection | null>(null);
  // Submitting or emptying the line (Escape too) ends the selection; so does leaving the line (see `inputRef`).
  createEffect(on(quickAdd.input, (text) => text.trim() === "" && setSlotSelection(null)));

  /** Put `words` (a day and a time or range) into the command line, focus it and leave the caret at the end. */
  const fillLine = (words: string) => {
    const filled = fillSlot(quickAdd.input(), slotPrefill, words);
    slotPrefill = filled.prefill;
    quickAdd.setInput(filled.text);
    commandInput?.focus();
    commandInput?.setSelectionRange(filled.text.length, filled.text.length);
  };

  /** Click to add (D90): put the day and time of an empty slot into the command line, focus it and leave the caret at the end. */
  const pickSlot = (date: DateString, minute: Minutes) => {
    setSlotSelection(null);
    fillLine(slotWords(date, minute, app.today()));
  };

  /** Drag to add (D103): the same, with the day and the range that was dragged, which stays drawn on the grid. */
  const pickRange = (range: SlotSelection) => {
    fillLine(slotRangeWords(range.date, range.start, range.end, app.today()));
    setSlotSelection(range);
  };

  /** Minutes the occupied span of an occurrence on `date` cuts into the planned nights of the shown week (stored and standing); `null` without nights. */
  const sleepCut = (date: DateString, occupied: Span): number | null => {
    const stored = app.weekData().occurrences;
    const nights = [
      ...stored.filter((o) => app.plugins.isBackground(o.type_id)),
      ...standingNights(app.plugins.proposals(), app.plugins.isBackground, stored),
    ];
    if (nights.length === 0) return null;
    return totalMinutes(conflictSpans(occupied, nights.map((n) => inFrame(sleepSpan(n), n.date, date))));
  };

  useShortcuts(
    {
      quickAdd: () => commandInput?.focus(),
      search: () => {
        settings.hide();
        app.openSearch();
      },
      day: () => view.setMode("day"),
      week: () => view.setMode("week"),
      month: () => view.setMode("month"),
      prev: view.prev,
      next: view.next,
      today: view.goToday,
      undo: () => void app.undo(),
      nextProposal: () => app.stepProposal(1),
      prevProposal: () => app.stepProposal(-1),
      // A, E and X act on the open card; while its edit form is up, only the form's own buttons do.
      acceptProposal: () => proposals.editing() || void proposals.accept(),
      editProposal: () => void proposals.startEdit(),
      dismissProposal: () => proposals.editing() || void proposals.dismiss(),
      acceptAll: () => void proposals.acceptAll(),
      settings: app.toggleSettings,
      // The selected item's keys (D92): each acts on what the panel shows, and does nothing with no item open.
      toggleTimer: app.itemKeys.toggleTimer,
      deleteItem: app.itemKeys.remove,
      nudgeEarlier: () => app.itemKeys.nudge(-1),
      nudgeLater: () => app.itemKeys.nudge(1),
      dayEarlier: () => app.itemKeys.moveDay(-1),
      dayLater: () => app.itemKeys.moveDay(1),
      shorter: () => app.itemKeys.resize(-1),
      longer: () => app.itemKeys.resize(1),
      // The grid's hour height (D94): there are no hours to zoom in the month view.
      zoomIn: () => view.mode() !== "month" && app.grid.zoomIn(),
      zoomOut: () => view.mode() !== "month" && app.grid.zoomOut(),
      zoomReset: () => view.mode() !== "month" && app.grid.resetZoom(),
    },
    // Escape leaves a field first (the shortcut handler does that), then closes the Settings screen, the search palette, the drawer, then the panel.
    app.closeTopmost,
    // The open drawer is modal, and the Settings screen replaces the calendar: no other shortcut acts on it.
    () => !drawer.open() && !settings.open(),
    // Settings → Keyboard can turn the single-character keys off (D109).
    app.shortcuts.singleKeys,
  );

  const calendar = () => (
    <div class="app" inert={settings.open()} aria-hidden={settings.open() ? "true" : undefined}>
      <Sidebar
        todos={todos}
        stats={app.stats()}
        pluginRows={pluginStatRows(app.plugins.state().stats, app.plugins.state().plugins)}
        pluginCount={app.plugins.state().plugins.length}
        degradedCount={degradedCount(app.plugins.state().plugins)}
        week={app.weekData().week}
        today={app.today()}
        mode={view.mode()}
        selected={view.selected()}
        onOpenTodo={app.openTodoBlock}
        onAddWorkTime={addWorkTime}
        drawerOpen={drawer.open()}
        onCloseDrawer={drawer.hide}
        closeRef={drawer.closeRef}
      />
      <Show when={drawer.open()}>
        <div class="scrim" aria-hidden="true" onClick={drawer.hide} />
      </Show>
      <div class="column" inert={drawer.open()}>
        <Toolbar
          title={view.title()}
          mode={view.mode()}
          onModeChange={view.setMode}
          narrow={view.narrow()}
          onPrev={view.prev}
          onToday={view.goToday}
          onNext={view.next}
          onSearch={app.openSearch}
          running={app.timerPill()}
          onOpenRunning={app.openRunning}
          onStopRunning={() => void app.stopRunning()}
          onZoomIn={app.grid.zoomIn}
          onZoomOut={app.grid.zoomOut}
          canZoomIn={app.grid.canZoomIn()}
          canZoomOut={app.grid.canZoomOut()}
          onSettings={app.toggleSettings}
          settingsRef={(el) => (settingsButton = el)}
          onTodos={drawer.show}
          openTodos={todos.openCount()}
          todosOpen={drawer.open()}
          todosRef={drawer.openerRef}
        />
        <ProposalStrip
          proposals={proposals}
          range={rangeWords(view.mode(), view.selected(), app.today())}
          onReview={() => app.stepProposal(1)}
          onAcceptAll={() => void proposals.acceptAll()}
        />
        <CalendarView
          view={view}
          data={data}
          clock={clock}
          onSelect={app.select}
          selectedKey={app.selectedKey()}
          preview={quickAdd.current()}
          window={app.grid.window()}
          plugins={app.plugins}
          blockTally={app.blockTally}
          onPickSlot={pickSlot}
          onPickRange={pickRange}
          selection={slotSelection()}
          onDragItem={app.dragItem}
        />
        <CommandLine quickAdd={quickAdd} presets={app.presets} commands={app.slash.list} kinds={app.kinds} pluginNames={app.pluginNames} inputRef={(el) => {
            commandInput = el;
            const leave = () => setSlotSelection(null);
            el.addEventListener("blur", leave);
            onCleanup(() => el.removeEventListener("blur", leave));
          }} />
      </div>
      <Show when={detail.selection()}>
        <DetailPanel
          detail={detail}
          clock={clock}
          todos={todos}
          blockTodos={blockTodos}
          warnings={app.plugins.warnings}
          plugins={app.plugins}
          kinds={app.kinds}
          commands={app.slash.list}
          presets={app.presets}
          sleepCut={sleepCut}
          toasts={app.toasts}
          deleteAsk={app.itemKeys.deleteAsk}
          inert={drawer.open()}
        />
      </Show>
      <ProposalCard
        proposals={proposals}
        plugins={app.plugins}
        inert={drawer.open()}
      />
      <SearchPalette search={app.search} commands={app.commands} today={app.today()} singleKeys={app.shortcuts.singleKeys()} />
    </div>
  );

  return (
    <MinuteClockContext.Provider value={app.now}>
      <CollectionsContext.Provider value={app.collections}>
        {calendar()}
        {/* Outside the calendar, which is inert while Settings is open: toasts stay visible and announced. */}
        <ToastRegion toasts={app.toasts} />
        <Show when={settings.open()}>
          <SettingsScreen settings={settings} plugins={app.plugins.state().plugins} shortcuts={app.shortcuts} />
        </Show>
      </CollectionsContext.Provider>
    </MinuteClockContext.Provider>
  );
}
