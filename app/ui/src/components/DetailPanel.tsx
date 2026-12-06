import { type Accessor, For, Show, createEffect, createMemo, createUniqueId } from "solid-js";
import { statLines } from "../lib/actual";
import type { Item, SlashCommand, Span, Warning } from "../lib/api";
import { type Clock, type DateString, dateOf } from "../lib/dates";
import { detailSubtitle, occurrenceKey } from "../lib/detailLabel";
import { type KindLabels, kindLabel } from "../lib/quickSummary";
import { BLOCK_TYPE_ID } from "../lib/todos";
import { blockOpenState, isBlockOpenSlot } from "../lib/todoFill";
import { findNode, linkableNodes, parentIdOf } from "../lib/todoTree";
import { runningSpan, timerOn } from "../lib/running";
import type { BlockTodoList } from "../state/blockTodos";
import type { Detail } from "../state/detail";
import { useNow } from "../state/minuteClock";
import type { Todos } from "../state/todos";
import { applicableFields, type FieldSlot, gridFields, isOverheadChain, itemWarnings, otherStepLists, rowsFields, warningsAbout } from "../lib/fieldSlots";
import type { PluginView } from "../state/plugins";
import type { Presets } from "../state/overheadPresets";
import type { Toasts } from "../state/toasts";
import { ActualSection } from "./ActualSection";
import { ByKey } from "./ByKey";
import { Badge } from "./Badge";
import { BlockTodos } from "./BlockTodos";
import { Button } from "./Button";
import { CommitInput } from "./CommitInput";
import { DetailFields } from "./DetailFields";
import { DetailType } from "./DetailType";
import { DuplicateSection } from "./DuplicateSection";
import { Kbd } from "./Kbd";
import { NotesSection } from "./NotesSection";
import { OverheadSection } from "./OverheadSection";
import { StepListSection } from "./StepListSection";
import { PanelFooter } from "./PanelFooter";
import { PanelStats } from "./PanelStats";
import { RowsSection } from "./RowsSection";
import { PlanActualGrid } from "./PlanActualGrid";
import { ScopeSelector } from "./ScopeSelector";

/** The identity of a field's section: the occurrence, the plugin and the field key. */
const sectionKey = (occurrence: string, slot: FieldSlot): string => `${occurrence}\u0000${slot.plugin}\u0000${slot.def.key}`;

/** The date of the occurrence on show: the selection's, else the item's own date. */
function selectedDate(detail: Detail, item: Item) {
  return detail.selection()?.date ?? item.date;
}

/** Props for {@link DetailPanel}. */
export interface DetailPanelProps {
  /** The selection and actions; the panel is meant to be rendered while `detail.selection()` is set. */
  detail: Detail;
  /** Source of "now", for the timer's elapsed time and whether Start now is offered. */
  clock: Clock;
  /** The sidebar's todo lists, whose inbox trees the "Move from inbox…" select offers, and the fill's proposals. */
  todos: Pick<Todos, "groups" | "asOf" | "threshold" | "proposedFor">;
  /** The todos linked to the shown block. */
  blockTodos: BlockTodoList;
  /** The plugins' warnings about an occurrence, worst first; their text is shown as the plugin wrote it. */
  warnings?: (itemId: string, date: DateString) => Warning[];
  /** The plugins: their fields (from the plugin list) and what they attached to the occurrence. Without it the panel shows the core fields only. */
  plugins?: Pick<PluginView, "state" | "occupancy" | "isBackground">;
  /** The item type labels of the registry; without them a type is named by its id. */
  kinds?: Accessor<KindLabels>;
  /** The slash commands of the backend, whose item types the Type picker offers; without them the picker has nothing to choose from. */
  commands?: Accessor<readonly SlashCommand[]>;
  /** The overhead presets. Required to show the overhead section. */
  presets?: Presets;
  /** Minutes an occupied span on a day cuts into sleep (0 if clear), or `null` if the nights are not known. */
  sleepCut?: (date: DateString, occupied: Span) => number | null;
  /** Where the panel says what it did that an undo would not make obvious (a preset applied). */
  toasts?: Pick<Toasts, "show">;
  /** Counts the delete keys pressed on a series: each one opens the footer's "Delete the whole series?" question (D92). */
  deleteAsk?: Accessor<number>;
  /** Make the panel inert (a modal drawer is open over it). */
  inert?: boolean;
}

/**
 * The right-hand item panel (screen 2b, core part): an `<aside>` labelled
 * "Item details", with the Type chip, the scope selector (repeating items
 * only), the "changed from its series" banner, an editable title, date,
 * repeat, start and end times, and the actions. Edits commit on change (the
 * title on blur or Enter) through {@link Detail}; a rejected edit puts the
 * stored value back and shows the error inline. Focus moves to the heading
 * whenever an item is opened (not for a quick-add, which keeps the command line).
 *
 * Below the fields: the core plan/actual grid and its summary lines, the
 * actual (Start now / Stop timer, Actual start and end), and the notes. The
 * running timer's live span follows the minute clock. A task block also has
 * its "Todos for this block".
 *
 * The plugins add to this (screen 2b): the fields that apply to the item's
 * type (its own and its extensions') are rows of the plan/actual grid, by
 * phase, and the step lists of the overhead extension are the "Overhead"
 * section, which shows the occupied chain with its owner and presets. A
 * `rows` field is a section of its own with the row editor; a warning that
 * points at a field (and row) shows under it, the others in the warning list.
 */
export function DetailPanel(props: DetailPanelProps) {
  const d = () => props.detail;
  const titleId = createUniqueId();
  const now = useNow(props.clock);
  /** What "Move from inbox…" offers; it only changes when the lists do. */
  const linkable = createMemo(() => {
    const lists = props.todos.groups();
    return lists ? linkableNodes(lists, props.todos.asOf()) : [];
  });
  /** The parent of a todo as the sidebar's lists know it, for the panel's outdent of a root whose parent is not drawn there. */
  const parentOf = (id: string) => {
    const lists = props.todos.groups();
    return lists ? parentIdOf(lists, id) : undefined;
  };
  /** A todo's text and the texts of its ancestors, from the sidebar's lists. */
  const describe = (id: string) => {
    const lists = props.todos.groups();
    const found = lists && findNode(lists, id);
    return found ? { text: found.node.todo.text, path: found.path } : undefined;
  };
  let heading: HTMLHeadingElement | undefined;
  createEffect(() => {
    // Wait for the item (or a load error) so the heading is announced with its title.
    if (!d().focusPending() || !(d().item() || d().error())) return;
    heading?.focus();
    d().focusHandled();
  });

  return (
    <aside class="dp" aria-label="Item details" inert={props.inert === true}>
      <div class="dp-top">
        <h2 class="dp-kind" tabIndex={-1} ref={heading}>
          {d().item() ? kindLabel(d().item()?.type_id ?? "", props.kinds?.()) : "Details"}
          <Show when={d().item()?.title}>
            {(text) => <span class="visually-hidden">: {text()}</span>}
          </Show>
        </h2>
        <Show when={d().logged()?.actual}>
          <Badge tone="success">Logged</Badge>
        </Show>
        <Button
          variant="ghost"
          size="sm"
          class="dp-close"
          aria-label="Close details"
          aria-keyshortcuts="Escape"
          onClick={d().close}
        >
          <Kbd aria-hidden="true">Esc</Kbd>
        </Button>
      </div>
      <div class="dp-body">
        <Show when={d().error()}>
          {(message) => (
            <p class="dp-error" role="alert">
              {message()}
            </p>
          )}
        </Show>
        <Show when={d().logged()?.fieldsError}>
          {(reason) => (
            <p class="dp-hint dp-fields-error" role="status">
              Plugin fields could not be read: {reason()}
            </p>
          )}
        </Show>
        <Show when={d().item()}>
          {(item) => {
            const date = () => selectedDate(d(), item());
            const recurring = () => item().recur !== null;
            const plan = () => ({ start: item().start_min, end: item().start_min + item().dur_min });
            const timer = () => timerOn(item(), date());
            // What the grid and the summary compare with the plan: the running span so far, else the logged actual.
            const actual = () => {
              const t = timer();
              return t ? runningSpan(t, now().getTime()) : (d().logged()?.actual ?? null);
            };
            // The task block's "Open for todos" is the switch of "Todos for this block", not a row of the grid.
            const slots = () =>
              applicableFields(props.plugins?.state().plugins ?? [], item().type_id).filter(
                (slot) => !isBlockOpenSlot(slot, item().type_id),
              );
            const chainSlots = () => slots().filter(isOverheadChain);
            const listSlots = () => otherStepLists(slots());
            const tableSlots = () => rowsFields(slots());
            // Warnings that point at a field show under it (the grid's fields and the tables); the rest are listed below.
            const warningsHere = () => props.warnings?.(item().id, date()) ?? [];
            const listedWarnings = () => itemWarnings(warningsHere(), [...gridFields(slots()), ...tableSlots()]);
            // A field takes a value for one day or for the whole series, never for "this and later".
            const planLocked = () =>
              recurring() && d().scope() === "future" ? "Choose This day or All days to edit plan fields." : null;
            const scopeAll = () => recurring() && d().scope() === "all";
            // The switch waits for the logged values, so it never shows Off before they have loaded.
            const openState = () => {
              const logged = d().logged();
              return logged ? blockOpenState(logged.fields, recurring() ? logged.seriesFields : undefined) : null;
            };
            return (
              <>
                <Show when={recurring()}>
                  <ScopeSelector value={d().scope()} onChange={d().setScope} />
                </Show>
                <Show when={item().detached_from}>
                  <div class="dp-banner">
                    <span>Changed from its repeating series.</span>
                    <Button variant="ghost" size="sm" onClick={() => void d().restore()}>
                      Undo changes
                    </Button>
                  </div>
                </Show>
                <div class="dp-head">
                  <label class="visually-hidden" for={titleId}>
                    Title
                  </label>
                  <CommitInput
                    id={titleId}
                    type="text"
                    class="dp-title"
                    placeholder={kindLabel(item().type_id, props.kinds?.())}
                    value={item().title}
                    normalize={(typed) => typed.trim()}
                    onCommit={(title) => d().rename(title)}
                  />
                  <p class="dp-sub">{detailSubtitle(item(), date())}</p>
                </div>
                <DetailType
                  typeId={item().type_id}
                  label={kindLabel(item().type_id, props.kinds?.())}
                  commands={props.commands?.() ?? []}
                  onPick={(typeId, label) => void d().setType(typeId, label, props.plugins?.isBackground(typeId) ?? false)}
                />
                <DetailFields detail={d()} item={item()} date={date()} night={props.plugins?.isBackground(item().type_id) ?? false} />
                <PlanActualGrid
                  date={date()}
                  plan={plan()}
                  actual={actual()}
                  running={timer() !== null}
                  fields={d().logged() ? gridFields(slots()) : []}
                  data={d().logged()?.fields ?? []}
                  seriesData={recurring() ? (d().logged()?.seriesFields ?? []) : undefined}
                  planLocked={planLocked()}
                  scopeAll={scopeAll()}
                  fieldWarnings={(slot) => warningsAbout(warningsHere(), slot)}
                  onWrite={(row, phase, value) => d().setPluginField(row.slot.plugin, row.slot.def.key, phase, value)}
                  onClear={(row, phase, from) => d().clearPluginField(row.slot.plugin, row.slot.def.key, phase, from)}
                />
                <PanelStats lines={statLines(plan(), actual(), timer() !== null)} />
                <Show when={listedWarnings().length > 0}>
                  <ul class="dp-warnings" aria-label="Warnings">
                    <For each={listedWarnings()}>
                      {(warning) => (
                        <li
                          class={`dp-warning dp-warning--${warning.severity}`}
                          data-stale={warning.stale ? "true" : undefined}
                          title={warning.stale ? `${warning.plugin}: last known, the plugin could not check again` : warning.plugin}
                        >
                          {warning.message}
                        </li>
                      )}
                    </For>
                  </ul>
                </Show>
                <Show when={d().logged()}>
                  {(logged) => (
                    <>
                      {/* By the field's own key (and the occurrence), never by position: every plugin update brings fresh field objects, and a table being edited must keep its unsaved rows and focus, on its own field. */}
                      <ByKey items={tableSlots()} key={(slot) => sectionKey(occurrenceKey(item().id, date()), slot)}>
                        {(slot) => (
                          <RowsSection
                            detail={d()}
                            slot={slot()}
                            data={logged().fields}
                            seriesData={recurring() ? logged().seriesFields : undefined}
                            scopeAll={scopeAll()}
                            locked={slot().def.phase === "actual" ? null : planLocked()}
                            warnings={warningsAbout(warningsHere(), slot())}
                          />
                        )}
                      </ByKey>
                      <Show when={chainSlots().length > 0 ? props.presets : undefined}>
                        {(presets) => {
                          const occupancy = () => props.plugins?.occupancy().get(occurrenceKey(item().id, date()));
                          const cut = () => {
                            const o = occupancy();
                            return o ? (props.sleepCut?.(date(), o.occupied) ?? null) : null;
                          };
                          return (
                            <OverheadSection
                              detail={d()}
                              slots={chainSlots()}
                              data={logged().fields}
                              seriesData={recurring() ? logged().seriesFields : undefined}
                              occupancy={occupancy()}
                              date={date()}
                              title={item().title || kindLabel(item().type_id, props.kinds?.())}
                              planMinutes={item().dur_min}
                              cut={cut()}
                              presets={presets()}
                              locked={planLocked()}
                              scopeAll={scopeAll()}
                              onApplied={(name) =>
                                props.toasts?.show(`Applied preset "${name}". Undo reverts the steps before and after separately.`)
                              }
                            />
                          );
                        }}
                      </Show>
                      <ByKey items={listSlots()} key={(slot) => sectionKey(occurrenceKey(item().id, date()), slot)}>
                        {(slot) => <StepListSection detail={d()} slot={slot()} data={logged().fields} locked={planLocked()} />}
                      </ByKey>
                      <ActualSection
                        detail={d()}
                        item={item()}
                        date={date()}
                        actual={logged().actual}
                        now={now}
                        night={props.plugins?.isBackground(item().type_id) ?? false}
                      />
                      <NotesSection
                        logged={logged()}
                        recurring={recurring()}
                        date={date()}
                        onSave={d().setNote}
                      />
                    </>
                  )}
                </Show>
                <Show when={item().type_id === BLOCK_TYPE_ID}>
                  <BlockTodos
                    detail={d()}
                    nodes={props.blockTodos.nodes()}
                    error={props.blockTodos.error()}
                    linkable={linkable()}
                    parentOf={parentOf}
                    today={dateOf(now())}
                    splitThreshold={props.todos.threshold()}
                    collapse={props.blockTodos.collapse}
                    load={props.blockTodos.load()}
                    open={openState()}
                    proposed={props.todos.proposedFor(item().id, date())}
                    describe={describe}
                  />
                </Show>
                <DuplicateSection
                  date={date()}
                  selectionKey={occurrenceKey(item().id, date())}
                  onDuplicate={(target) => void d().duplicate(target)}
                />
              </>
            );
          }}
        </Show>
      </div>
      <Show when={d().item()}>
        {(item) => (
          <PanelFooter
            recurring={item().recur !== null}
            selectionKey={occurrenceKey(item().id, selectedDate(d(), item()))}
            onSkip={() => void d().skip()}
            askToken={props.deleteAsk?.()}
            onDelete={() => void d().remove()}
          />
        )}
      </Show>
    </aside>
  );
}
