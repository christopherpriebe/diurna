import { type Accessor, For, Show, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, onMount } from "solid-js";
import type { Plugin, Proposal } from "../lib/api";
import { CARD_WIDTH_PX, cardPosition } from "../lib/cardPlacement";
import { formatDayShort } from "../lib/dates";
import { occurrenceKey } from "../lib/detailLabel";
import { findOccurrence } from "../lib/focus";
import { CARD_ID, type OverheadSummary, leaveText, overheadSummary, proposalFields, refKey } from "../lib/proposals";
import { nightLabel } from "../lib/nights";
import { formatTimeRange } from "../lib/time";
import type { PluginView } from "../state/plugins";
import type { Proposals } from "../state/proposals";
import { ActualForm } from "./ProposalActualForm";
import { EditForm } from "./ProposalEditForm";
import { Button } from "./Button";
import { Kbd } from "./Kbd";

/** Where the card starts when there is no box to put it beside. */
const FALLBACK_TOP_PX = 120;

/** Props for {@link ProposalCard}. */
export interface ProposalCardProps {
  /** The proposal screens' state: the focused proposal and the actions. */
  proposals: Proposals;
  /** The plugin state: the plugins (to name the proposer and label the fields), how each proposal is drawn (stale or not) and the overhead the plugins computed for it. */
  plugins: Pick<PluginView, "state" | "ghosts" | "occupancy" | "isBackground">;
  /** Make the card inert (a modal drawer is open over it). */
  inert?: boolean;
}

/**
 * The card of the focused proposal (screen 2c): a floating, non-modal dialog
 * beside the box it belongs to. It shows who proposed, the title and time, the
 * plugin's reason and the proposal's fields, and offers Accept, Edit and
 * Dismiss (`A`, `E`, `X`); Edit swaps the body for a small form (title, start,
 * end) whose Save accepts the proposal with that edit, in one step. A standing
 * proposal (a planned night) also has the actual start and end to log, which
 * accepts it with that actual.
 */
export function ProposalCard(props: ProposalCardProps) {
  const focusedKey = createMemo(() => {
    const p = props.proposals.focused();
    return p ? refKey(p) : null;
  });
  // The card is made anew for each proposal, so the forms start from that proposal's values; an update of the same proposal keeps it.
  let last: Proposal | undefined;
  const proposal = () => {
    last = props.proposals.focused() ?? last;
    return last as Proposal;
  };
  return (
    <Show when={focusedKey()} keyed>
      {(_key: string) => <Card {...props} proposal={proposal} />}
    </Show>
  );
}

/** The body of {@link ProposalCard} for one focused proposal. */
function Card(props: ProposalCardProps & { proposal: Accessor<Proposal> }) {
  const p = props.proposal;
  const headingId = createUniqueId();
  const key = () => occurrenceKey(p().context_id, p().date);
  const plugin = () => props.plugins.state().plugins.find((x) => x.id === p().plugin);
  const stale = () => props.plugins.ghosts().get(key())?.stale ?? p().stale;
  const overhead = () => overheadSummary(props.plugins.occupancy().get(key()), p().planned);
  let editButton: HTMLButtonElement | undefined;
  const { cardRef, style } = createCardPlacement(p, () => props.proposals.editing());
  // Back from the edit form: focus returns to the button that opened it.
  createEffect(
    on(
      () => props.proposals.editing(),
      (editing) => {
        if (!editing) queueMicrotask(() => editButton?.focus());
      },
      { defer: true },
    ),
  );

  return (
    <div
      ref={cardRef}
      id={CARD_ID}
      class="pc"
      role="dialog"
      aria-labelledby={headingId}
      data-testid="proposal-card"
      inert={props.inert === true}
      style={style()}
    >
      <Show
        when={!props.proposals.editing()}
        fallback={
          <EditForm
            proposal={p()}
            proposals={props.proposals}
            headingId={headingId}
            background={props.plugins.isBackground(p().type_id)}
          />
        }
      >
        <CardDetails
          proposal={p()}
          plugin={plugin()}
          proposals={props.proposals}
          headingId={headingId}
          stale={stale()}
          overhead={overhead()}
          night={props.plugins.isBackground(p().type_id)}
        />
        <CardActions proposals={props.proposals} editButtonRef={(el) => (editButton = el)} />
      </Show>
    </div>
  );
}

/**
 * Keeps the card beside the box of its proposal: places it on mount, when the
 * window resizes, when anything scrolls and when the proposal or the card's
 * height changes (`editing`). Hidden until the first placement.
 *
 * @returns `cardRef` for the card element and its inline `style`.
 */
function createCardPlacement(proposal: Accessor<Proposal>, editing: Accessor<boolean>) {
  let card: HTMLDivElement | undefined;
  const [pos, setPos] = createSignal<{ left: number; top: number } | null>(null);
  const place = () => {
    if (!card) return;
    const anchor = findOccurrence(proposal().context_id, proposal().date);
    const viewport = { width: window.innerWidth, height: window.innerHeight };
    // Without a box to sit beside (the ghost is outside the visible hours) the card goes to the top right.
    const rect = anchor?.getBoundingClientRect() ?? {
      left: viewport.width,
      right: viewport.width,
      top: FALLBACK_TOP_PX,
      bottom: FALLBACK_TOP_PX,
    };
    // The card stays in the calendar area (under the toolbar, above the command line), so it never covers the line's hints or its input.
    const area = document.querySelector<HTMLElement>("main.main")?.getBoundingClientRect();
    const vertical = area && area.height > 0 ? { top: area.top, bottom: area.bottom } : undefined;
    setPos(cardPosition(rect, { width: CARD_WIDTH_PX, height: card.offsetHeight }, viewport, vertical));
  };
  onMount(() => {
    place();
    window.addEventListener("resize", place);
    // The grid scrolls inside the page: scroll events do not bubble, so listen while they capture.
    document.addEventListener("scroll", place, true);
  });
  onCleanup(() => {
    window.removeEventListener("resize", place);
    document.removeEventListener("scroll", place, true);
  });
  createEffect(on([() => proposal().context_id, editing], () => queueMicrotask(place)));
  return {
    cardRef: (el: HTMLDivElement) => (card = el),
    style: () => {
      const at = pos();
      return at ? { left: `${at.left}px`, top: `${at.top}px` } : { visibility: "hidden" as const };
    },
  };
}

/** Props for {@link CardDetails}. */
interface CardDetailsProps {
  proposal: Proposal;
  /** The proposing plugin, if it is installed. */
  plugin: Plugin | undefined;
  proposals: Pick<Proposals, "logActual" | "startNote" | "busy">;
  headingId: string;
  stale: boolean;
  overhead: OverheadSummary;
  /** The proposal is a night of sleep (a background-layer type): the card names the night (D52). */
  night: boolean;
}

/** The card's read-only body: who proposed, title and time, stale warning, reason, fields and, for a standing proposal, the actual form. */
function CardDetails(props: CardDetailsProps) {
  const p = () => props.proposal;
  const standing = () => p().mode === "standing";
  const pluginName = () => props.plugin?.name ?? p().plugin;
  return (
    <div class="pc-body">
      <div class="pc-eyebrow">
        <span class={standing() ? "pc-swatch pc-swatch--solid" : "pc-swatch"} aria-hidden="true" />
        {standing() ? "Planned by" : "Proposed by"} {pluginName()}
      </div>
      <div class="pc-head">
        <h2 class="pc-title" id={props.headingId}>
          {p().title}
        </h2>
        <div class="pc-when">
          <Show when={props.night} fallback={<>{formatDayShort(p().date).replace(",", "")}</>}>
            {nightLabel(p().date)}
          </Show>{" "}
          · {formatTimeRange(p().planned.start, p().planned.end, p().date)}
          <Show when={leaveText(props.overhead)}>{(leave) => <> · {leave()}</>}</Show>
        </div>
      </div>
      <Show when={props.stale}>
        <p class="pc-stale" data-testid="stale-warning">
          Stale: {pluginName()} could not plan again, so this is its last proposal.
        </p>
      </Show>
      <Show when={p().reason}>
        <p class="pc-reason">{p().reason}</p>
      </Show>
      <CardFields proposal={p()} plugin={props.plugin} chain={props.overhead.chain} />
      <Show when={standing()}>
        <ActualForm proposal={p()} proposals={props.proposals} />
      </Show>
    </div>
  );
}

/** The plan fields of the proposal, then the overhead chain; nothing when there are none. */
function CardFields(props: { proposal: Proposal; plugin: Plugin | undefined; chain: string | null }) {
  const rows = createMemo(() => proposalFields(props.proposal, props.plugin));
  return (
    <Show when={rows().length > 0 || props.chain}>
      <dl class="pc-fields">
        <For each={rows()}>
          {(row) => (
            <>
              <dt>{row.label}</dt>
              <dd>{row.value}</dd>
            </>
          )}
        </For>
        <Show when={props.chain}>
          {(chain) => (
            <>
              <dt>Overhead</dt>
              <dd>{chain()}</dd>
            </>
          )}
        </Show>
      </dl>
    </Show>
  );
}

/** Props for {@link CardActions}. */
interface CardActionsProps {
  proposals: Pick<Proposals, "accept" | "startEdit" | "dismiss" | "busy" | "position" | "visible">;
  /** Receives the Edit button, which gets the focus back when the edit form closes. */
  editButtonRef: (el: HTMLButtonElement) => void;
}

/** Accept, Edit and Dismiss with their keys, and the proposal's place among the ghosts (`2 of 3`). */
function CardActions(props: CardActionsProps) {
  return (
    <div class="pc-actions">
      <Button
        variant="primary"
        size="sm"
        aria-keyshortcuts="A"
        disabled={props.proposals.busy()}
        onClick={() => void props.proposals.accept()}
      >
        Accept <Kbd aria-hidden="true">A</Kbd>
      </Button>
      <Button
        ref={props.editButtonRef}
        variant="secondary"
        size="sm"
        aria-keyshortcuts="E"
        disabled={props.proposals.busy()}
        onClick={() => props.proposals.startEdit()}
      >
        Edit <Kbd aria-hidden="true">E</Kbd>
      </Button>
      <Button
        variant="ghost"
        size="sm"
        aria-keyshortcuts="X"
        disabled={props.proposals.busy()}
        onClick={() => void props.proposals.dismiss()}
      >
        Dismiss <Kbd aria-hidden="true">X</Kbd>
      </Button>
      <Show when={props.proposals.position() !== null}>
        <span class="pc-pos">
          {props.proposals.position()} of {props.proposals.visible().length}
        </span>
      </Show>
    </div>
  );
}
