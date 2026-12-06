# Design notes

Summary of the Claude Design export in `docs/design/` (unzipped from `docs/Diurna desktop UI design.zip`).

## Files

- `Diurna.dc.html`: the design index. Round 1 compares three week-view directions (1a Ledger, 1b Ink, 1c Night). Round 2, **"Ink, built out"**, is the chosen direction: 1b with the diagonal overhead hatch from 1a. Screens 2a to 2e below.
- `DiurnaWeek.dc.html`: the week view component (all three directions, `direction` and `theme` props). Read its `renderVals()` for exact geometry: hour height 36px, grid from 6:00 (`T0 = 360`) to 1:00 next day (`T1 = 1500`). The built grid's hour height is the default of four zoom levels (28, 36, 48 and 64px; `=`, `-` and `0` or the toolbar's − and + buttons) and its drawn hours can be narrowed in Settings → General (D94). The built grid draws 0:00–1:00 next day and opens near 6:00 (or on now) in a scroll container (D53).
- `DiurnaApp.dc.html`: the app shell plus the 2b to 2e screens (detail panel, ghost proposals, command palette, plugin settings).
- `_ds/ultra-minimal-design-system-*/`: the "Ultra-Minimal" design system (React bundle + CSS). `_ds_bundle.css` holds all tokens and component classes.
- `uploads/diurna.html`: the original single-file prototype (copied to `docs/prototype.html`). It defines **behaviour**; its colours are superseded by the design system.

## Design system: "ink on paper"

Monochrome, flat, type-led, soft rounded corners. Light theme is warm paper with near-black ink; dark is the inverse. The accent is the ink itself. Colour appears only for semantic tones (success, warning, danger).

Tokens (CSS custom properties, use them, never hard-code hex):

| Group | Tokens | Light / dark examples |
| --- | --- | --- |
| Colour | `--color-bg`, `-surface`, `-surface-sunken`, `-border`, `-border-strong`, `-text`, `-text-muted`, `-text-subtle`, `-text-inverse`, `-accent` (+`-hover`, `-active`, `-soft`), `-on-accent`, `-success`, `-warning`, `-danger` (+`-soft`, `-hover`), `-focus-ring`, `-overlay` | bg `#f6f4ee` / `#15140f`; text `#201e18` / `#ece9df`; danger `#9e392c` / `#d98a7c` |
| Space | `--space-0` to `--space-10` | 0, .25, .5, .75, 1, 1.5, 2, 3, 4, 6, 8 rem |
| Type | `--text-xs` (.75rem), `-sm` (.8125rem), `-base`, `-md`, `-lg`, `-xl`, `-2xl`, `-3xl`, `-display`; `--font-sans` (system UI), `--font-mono` (ui-monospace / SF Mono) | |
| Radius | `--radius-sm` .375rem, `-md` .625rem, `-lg` .875rem, `-xl` 1.25rem, `-full` | |
| Shadow | `--shadow-sm`, `-md`, `-lg` | |

Theme: `data-theme="light|dark"` on `<html>`; no attribute follows the OS.

Utility classes: `text-muted`, `text-subtle`, `text-sm`, `mono`, `eyebrow` (uppercase mono label), `numeral` (tabular figures), `stack`, `cluster`, `grid`, `divider`.

Components (React upstream; we port the look to SolidJS): Alert, Badge, Button (primary, secondary, ghost, danger; sm, md, lg), Card, Checkbox, Field, Input, Kbd, Menu, Modal, Progress, Segmented, Select, Switch, Table, Tabs, Textarea, Toast, Tooltip, plus layout Stack / Cluster / Grid / Divider.

## Visual grammar (applies everywhere)

- **Outline = plan, solid ink = what happened.** Late starts and overruns show as fill spilling past the outline.
- **Dashed = proposal** (ghost), not yet a plan.
- **Overhead** (commute, warm-up, shower) is attached above/below the item with a **diagonal hatch**.
- **Sleep** is one continuous tinted band with a ruled bedtime and wake line. Minutes that cut into sleep get a red (danger) hatch exactly over the conflicting span.
- **Now** line on today's column. Past half of the week reads dark, future stays open.
- Everything is keyboard reachable; shortcuts are shown where they're used (`Kbd`).

## Screens

- **App shell**: left sidebar (brand "Diurna"; todos: Carried over, Inbox with "Add a todo", Scheduled; "This week" stats such as "Sleep, avg 6h 58m / 7h 30m", "Running 6 / 27 km"; footer "Saved locally · N plugins"). Toolbar: ‹ Today ›, range title "Oct 12 – 18, 2026", Search / Commands with ⌘K. Beyond the design: while a timer runs, a pill with a live dot, the item's title, the elapsed time and a Stop button sits before the view switch; past the planned end it turns danger-toned and reads `+12m over` (D89).
- **2a Week**: Ink week grid, hatch overhead. **Quick-add is a terminal-style command line at the bottom** (`› run 8k easy sat 7am`), showing its parse as a summary line ("Run · easy 8 km · Sat 17 · 7:00–7:50am · +25m", "−1h 10m sleep"), Tab cycles other parser readings, ↵ adds. A dashed preview of the parse is drawn on the grid. (Since D65 a plain `run 8k easy sat 7am` is an event; `/run` is the command that makes a run, so the export's example needs the slash.)
- **Dragging an item (beyond the design, D101):** an item box can be dragged to move it and by its bottom edge to resize it. The box stays where it was, faint, and the item as it would be is drawn at the new place as a solid box with the selected ring and the new time range on its second line (solid, not dashed: dashed means proposal). No new token or class of the design system.
- **Dragging an item in the month view (beyond the design, D123):** a chip can be dragged onto another day's cell. The chip stays where it was, faint; the cell under the pointer gets the selected day's inset ring and the sunken-surface tint, and its list starts with a solid copy of the chip (the selected look, time and title). Solid, not dashed. Not in the narrow month, where items are dots. No new token.
- **Dragging on an empty slot (beyond the design, D103):** pressing an empty part of a column and dragging selects a time range of that day: a box with a faint ink tint and a solid muted outline, the range on its first line, under the items. Letting go fills the command line with it (`fri 3pm-4:30pm `) and the box stays until the line is submitted or left. Solid, not dashed (the dashed preview of the parse is drawn over it once the line is read). No new token or class of the design system.
- **2b Item detail**: right panel. Core time and plugin fields share one plan/actual grid: plan cells outlined, actual cells solid ink, difference written in. Plan-only and actual-only fields as the manifest declares. Overhead shows the full occupied chain labelled with the owning plugin.
- **2c Ghost proposals**: dashed ghosts on the grid. `G` steps through them; the focused one opens a card with the plugin's reason, fields and Accept / Edit / Dismiss on `A`, `E`, `X`. A strip under the toolbar counts pending proposals ("Running proposes 2 runs this week · G review one by one · ⇧A accept all") and flags stale ones from a paused plugin.
- **2d Command palette** (⌘K): commands labelled with their plugin; the selected one previews its result. Items and proposals match too, with the same outline/dashed glyphs as the grid. Beyond the design: a query that is wholly a date (`dec 3`, `fri`, `12/25`) adds a "Go to Thu, Dec 3, 2026" row under a "Date" heading before everything else (D88), and `copy to fri` adds a "Copy Wed, Oct 14 to Fri, Oct 16" row under a "Copy" heading in the same place (D96). Proposals are listed under their own "Proposals" heading after the hits, not inside Items (D114), and the design's "Go to" group holds the Settings sections, Today and the three views with their key caps (D115).
- **Settings → Keyboard (beyond the design, D109):** above the shortcut list, one row "Single-key shortcuts" with a hint and a `Switch` (On by default). Off, only the shortcuts with ⌘, Ctrl or Alt, Escape and the arrows work, and a muted note under the row says so. No new token or class: the row is the General page's `st-pref` row.
- **2e Settings → Plugins**: sections General, Calendar, Keyboard, Plugins, Data and backup. Plugin rows show name, id + version + `wasm`, what it provides (Item type · Planner · Rules · Stats), call time or status badge (Degraded, Partial, Off). A degraded row explains what happened, shows the log, offers Retry now / Full log / Hide stale proposals and says data is safe. The selected plugin's detail shows settings generated from its manifest, "Provides", "Reads", "Permissions", last run, View log / Uninstall. Built-ins listed with call times. Footer "Diurna 0.3 · plugin API 0.1" (as the design export shows it; the app speaks contract 0.2 only, D69).

## Small deviations from the export: layout at narrow widths

- **Plugin rows (2e):** a row narrower than 480px (the detail panel is open on a laptop window, or a phone) drops the "provides" column, which stays in the detail panel, so the status badge keeps its room beside the name and the switch.
- **Plan/actual grid (2b):** when an actual cell is too narrow for its value and its difference, the difference wraps under the value and the cell grows, instead of being cut off.
- **Conflict hatch (2a):** the title and second line of an item or ghost that cuts into sleep sit on the paper (the ink on an ink fill), like the overhead labels, so the danger hatch never makes them unreadable.
- **Floating layers above the command line:** the toasts and the proposal card stay clear of the 46px command line (`--cmdline-height`); a phone's item sheet, which covers the line, keeps its own toast offset. The command line's focus ring is inset from the row's edges, and the type chip has its own 11.5px size in the command line and the item panel alike.

- **Second visual round (layout, no new token):**
  - An empty actual cell ("Not logged") has a solid `--color-border-strong` outline: dashed means a proposal.
  - In the plugin settings form the two columns share their rows (subgrid), so inputs line up when a label wraps; hints sit 4px apart.
  - The compact month's dots start at the day number's text inset (8px).
  - The Run panel's Type segments size to their label; unselected Effort steps use `--color-text-muted` (4.5:1).
  - The hour label under the "now" chip, and one the scroll area's edge would cut in half, is not drawn (`visibility: hidden`). Bed and wake labels sit above items on a paper backing.
  - A todo chip wider than its row wraps instead of running into the sidebar's edge.
  - The off Switch has a muted ring (3:1) and its state word is muted (4.5:1).
  - In a search row the date shortens before the title (the date keeps about ten characters).

## Deviations from the export: task management (M5)

The export has no task-management screens (D59), so these were designed here from the tokens and the visual grammar above. Nothing in them is a new token or component class from the design system.

- **Todo trees and their chips.**
  - Subtasks are nested lists, indented per level up to 6, with a disclosure triangle (a small button) per parent. Deeper rows stop indenting and show a small depth number.
  - Each row has one wrapping chip line under the text: due date, priority, estimate (or "Guess 3h → Parts 2h 15m" on a parent), "+25%", "1 unestimated", and subtasks done/total in mono. Chips are plain muted text, not filled badges. Only the semantic tones have colour: danger for overdue or late, warning for "Too long" and for the note chips ("+25%", "n unestimated"). The priority chip is the one emphasised chip: semibold, in the text colour.
  - A due date or priority inherited from a parent is shown only when it differs from the parent's, and then in the subtle tone.
- **Tentative (Proposed) rows.** A proposal follows the dashed-means-proposal rule, and is never stored.
  - In the sidebar it is one muted line under the leaf ("→ Deep work, Thu 1pm ✓ ×"), with no dashed border, so a long list doesn't turn into boxes.
  - In a block's panel it is a dashed rounded box with a mono "PROPOSED" tag, the todo's path, ✓ and ×.
- **Block load line on the grid.** A task block's second line adds the done and linked leaves, and `+n` for proposals (" · 2/5 +2"), in muted text after a middle-dot separator. A box with one row shows it only in its tooltip. This is the one place the grid shows todo data.
- **The "Too long" chip.** A warning-tone chip, "Too long — split into subtasks", with a quiet text button "Split…". Parents never show it, and a leaf shows one warning at most; other fill notes ("No open block with room") are muted.
- **The fill switch replaces the generic row.** For `core/block`, the panel shows a `Switch` "Fill this block with todos" in place of the generic plan-field row for `open` ("Open for todos"). On a repeating block a small line under it turns this day on or off alone ("Turn off for this day only") or goes back ("Use series value").
- **The "Doesn't fit" notice.** A sidebar section, after Done and before the week stats, for estimated todos that no open block can take. Each row has the todo, its due note and an "Add work time" text button. It is not an Alert or a banner: it must not look like an error.
- **Hint text contrast.**
  - The hint under the todo field ("due fri · !high · 45m") used `--color-text-subtle`, about 2.9:1 on the paper background, the same as `.dp-hint`. That is under the 4.5:1 for small text.
  - The hint (sidebar and panel) now uses `--color-text-muted`. The look hardly changes.
  - **Recorded deviation:** `.dp-hint` elsewhere, the placeholders, the "PROPOSED" tag, the override line and the breadcrumb path (`.todo-path`) keep `--color-text-subtle`, as in the export. They are secondary text with the same low contrast in the light theme. Raising them would change the export's look in many places, so it is left for a design decision.

## Deviations from the prototype: the slash command line (M6)

The prototype's quick-add (`parseQuick`) reads kind words: a first word of `event`, `block`, `task` or `sleep` picks the type, so "sleep 11pm 7am" makes a night. D65 replaces that, because a title then decides the type. The export has no screens for this, so these were designed here from the existing tokens and the quick-add line's look. Nothing is a new token or component class.

- **Plain text is an event.** No kind word. A type is chosen with a slash command first in the line (`/sleep 11pm 7am`, `/block essay 9-11am`, `/todo report due fri`) or with the type chip.
- **The command list.** Typing `/` opens the quick-add listbox above the line with the commands: a mono `/name`, a colour dot, the description, and the plugin's name at the right in the subtle tone. It uses the same listbox, selected-row and focus styling as the readings list.
- **The type chip.** The first part of the summary line is a small outlined chip with a colour dot, the type's label and a caret (`[● Sleep ▾]`). It opens the type picker, a small menu (dot, label, the command in mono at the right, the current type bold). It reads as a control, not a badge.
- **The habit hint.** When a plain line starts with a command's name, a quiet muted line in the summary says "/sleep makes it a Sleep". It is not a warning and has no colour.
- **The reserved-command hint.** Typing `/go` or `/help`, which D65 reserves and D118 does not build, shows the same quiet muted line (no warning colour, not live): "⌘K goes to dates and places" (`Ctrl+K` off a Mac) or "Type / to list the commands". The core's warning stays and Enter still adds an event.
- **The panel's Type row.** In the detail panel the "Kind" segmented control (Event / Task block) is replaced by a "Type" row that holds the same chip and picker, for every item including plugin types. The panel's This / This and later / All scope applies to it, and a toast says what changed.
- **Placeholder and hints.** The placeholder shows the slash forms (`gym tue 6pm 1h · /block essay 9-11am · /sleep 11:30pm 7am · /todo report due fri`), and the empty line shows `/ add` and `⌘K commands`. The placeholder keeps `--color-text-subtle`, as in the export.

## Upgrading wasmtime

The host embeds wasmtime; the guest side (plugins) is `wit-bindgen`. They meet only in the component binary, so they move independently (D19).

1. **Check the support window first.** wasmtime gives security fixes to the current and the previous major version only. Read its release policy ("Wasmtime's release process" / "Security and support" in the Wasmtime book and the `RELEASES.md` of the wasmtime repository) and compare with the pinned major. If the pin is two majors behind, upgrade now.
2. **Bump the host.** In `crates/diurna-host/Cargo.toml`, set `wasmtime` and `wasmtime-wasi` (both the dependency and the dev-dependency lines) to the new major. Then run `cargo update -p wasmtime -p wasmtime-wasi` and read `cargo tree -p diurna-host -i wit-parser` to see which `wit-parser`, `wit-component` and `wasmparser` line wasmtime now uses.
3. **Match the tooling to it.** Set the workspace `wit-parser` in `Cargo.toml` and `wit-component` in `crates/diurna-host/Cargo.toml` (dev-dependency) to that line. `diurna-wasm-build`, the SDK tests and the host tests take `wit-parser` from the workspace.
4. **Port what broke.** The usual suspects:
   - `crates/diurna-host/src/wasm/state.rs`: the only file that implements wasmtime-wasi p2 internals (`HostWallClock`, `HostMonotonicClock`, the replaced `monotonic_clock` linker entry, `StdoutStream`, `OutputStream`, `Pollable`, `IsTerminal`, `WasiView`).
   - `crates/diurna-host/src/wasm/bindings.rs` (the `component::bindgen!` options) and `limits.rs` (`ResourceLimiter`, fuel, the epoch deadline).
   - `crates/diurna-host/tests/common/base_component.rs`, which calls `wit-component`'s `embed_component_metadata` (its signature has grown an argument before).
5. **Try the guest.** Set `wit-bindgen` in `crates/diurna-sdk/Cargo.toml` (both lines) to the newest release; run `cargo update -p wit-bindgen`. Two `wit-parser` versions in `Cargo.lock` are fine.
   Also check that every `[profile.dev.package.<name>]` entry in the workspace `Cargo.toml` (TD-02) still names a package in `Cargo.lock`: a renamed crate only gives a cargo warning and silently loses its `opt-level`.
6. **The net.** `cargo xtask check` runs all of it. The tests that matter most:
   - `crates/diurna-host/tests/plugin_headroom.rs`: every in-tree plugin under a tenth of every budget. If the fuel of a call moves a lot, the new cranelift emits different code; look before raising a budget.
   - `wasm_runtime.rs`, the `wasm_limits_*` tests (deny-all WASI, fixed clocks, memory caps, fuel, deadline, a sleeping plugin returns at once).
   - the unit tests in `wasm/state.rs` (log streams and clocks).
   - `cargo xtask validate <wasm>` on a built plugin.
7. **Record it.** Amend D19 with the versions and what held or broke.
