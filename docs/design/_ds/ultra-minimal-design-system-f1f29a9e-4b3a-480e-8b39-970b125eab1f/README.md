# Ultra-Minimal DS — building with it

An **"ink on paper"** system: monochrome, flat, type-led, with soft rounded
corners. Light = warm paper / near-black ink; dark = the inverse. The accent is
the ink itself, so UI is monochrome unless a brand hue is set.

## Setup

1. **Load the stylesheet once** at the app root — nothing is styled without it:
   `import "ultra-minimal-ds/styles.css"`.
2. **Theme**: set `data-theme="light"` or `data-theme="dark"` on `<html>`.
   Omit the attribute to follow the OS (`prefers-color-scheme`).
3. **No provider is required** for styling — components render correct markup on
   their own. The one exception is toasts: wrap the app in `<ToastProvider>` and
   call `useToast().show(message, { tone })` to raise them.

## Styling idiom

Two layers, both real here — **prefer component props; reach for classes/vars only for layout glue and one-off tweaks:**

- **Props carry the design language.** `<Button variant="primary|secondary|ghost|danger" size="sm|md|lg">`,
  `<Badge tone="neutral|accent|success|warning|danger">`, `<Alert tone>`,
  `<Input invalid>`. Semantic tone props (`success|warning|danger`) are the only
  color; everything else is ink.
- **Layout components, not raw divs**: `Container`, `Stack` (vertical gap),
  `Cluster` (horizontal wrap), `Grid` (auto-fit), `Divider`.
- **Utility classes** (from `styles.css`) for text and glue — real names:
  `text-muted`, `text-subtle`, `text-sm`, `mono`, `eyebrow` (uppercase mono
  label), `numeral` (tabular figures), `lede` (intro paragraph), `display`
  (oversized heading), `measure` (~60ch), `container`, `stack`, `cluster`,
  `grid`, `divider`.
- **Design tokens** as CSS vars for any custom spacing/color: `var(--space-1…10)`,
  `var(--text-xs…3xl)`, `var(--radius-sm|md|lg|xl|full)`,
  `var(--color-bg | -surface | -surface-sunken | -border | -text | -text-muted |
  -accent | -success | -warning | -danger)`. Never hard-code hex — use the vars
  so light/dark both work.

**To brand it:** override `--color-accent` (+ `-hover`, `-active`, `-soft`,
`-on-accent`) on `:root`; every primary button, link, and focus ring follows.

## Where the truth lives

- `_ds/ultra-minimal-ds/styles.css` and its `@import`s (`tokens.css`,
  `_ds_bundle.css`) — the full class + token vocabulary.
- Each component's `<Name>.prompt.md` (usage) and `<Name>.d.ts` (prop contract).

## Idiomatic example

```tsx
import { Card, Stack, Cluster, Button, Badge, Field, Input } from "ultra-minimal-ds";

<Card>
  <Card.Header>
    <Cluster style={{ justifyContent: "space-between" }}>
      <Card.Title>Invite teammate</Card.Title>
      <Badge tone="accent">New</Badge>
    </Cluster>
  </Card.Header>
  <Card.Body>
    <Stack>
      <Field>
        <Field.Label htmlFor="email">Email</Field.Label>
        <Input id="email" type="email" placeholder="you@example.com" />
        <Field.Help>They'll get an invite link.</Field.Help>
      </Field>
      <Button variant="primary">Send invite</Button>
    </Stack>
  </Card.Body>
</Card>
```

# UltraMinimal (ultra-minimal-ds@1.0.0)

This design system is the published ultra-minimal-ds React library, bundled as a single
browser global. All 31 components are the real upstream code.

## Where things are

- `_ds_bundle.js` — the whole-DS bundle at the project root; loads every component to `window.UltraMinimal`. First line is a `/* @ds-bundle: … */` metadata header.
- `styles.css` — the single stylesheet entry: it `@import`s the tokens, fonts, and component styles (`_ds_bundle.css`). Link this one file.
- `components/<group>/<Name>/<Name>.prompt.md` (example JSX + variants), `<Name>.d.ts` (types), `<Name>.html` (variant grid).
- `tokens/*.css` — CSS custom properties, names verbatim from upstream.
- `fonts/` — `@font-face` files + `fonts.css` (when the package ships fonts).

For a specific component, `read_file("components/<group>/<Name>/<Name>.prompt.md")`.

## Loading

Add these two lines to your page once (React must be on the page first):

```html
<link rel="stylesheet" href="styles.css">
<script src="_ds_bundle.js"></script>
```

Components are then available at `window.UltraMinimal.*`. Mount into a dedicated child node (e.g. `<div id="ds-root">`), not the host page's own React root, so the two trees don't collide:

```jsx
const { Alert } = window.UltraMinimal;
ReactDOM.createRoot(document.getElementById('ds-root')).render(<Alert />);
```

## Tokens

70 CSS custom properties from ultra-minimal-ds. Names are
preserved verbatim from upstream. They are declared inside `_ds_bundle.css` (this DS ships one compiled stylesheet rather than separate token files).

- **color** (32): `--text-xs`, `--text-sm`, `--text-base`, …
- **spacing** (11): `--space-0`, `--space-1`, `--space-2`, …
- **typography** (10): `--font-sans`, `--font-mono`, `--weight-normal`, …
- **radius** (5): `--radius-sm`, `--radius-md`, `--radius-lg`, …
- **shadow** (3): `--shadow-sm`, `--shadow-md`, `--shadow-lg`
- **other** (9): `--leading-tight`, `--leading-snug`, `--leading-normal`, …

## Components

### general
- `Alert` — Alert  an inline message with a colored left rule. Pass title for a bold
- `Avatar` — Avatar  a circular user image, falling back to monospace initials. (compound: `Avatar.Group`)
- `Badge` — Badge  a small, pill-shaped uppercase monospace label for status and
- `Breadcrumbs` — Breadcrumbs  a slash-separated navigation trail. The final item renders as
- `Button` — Button  the primary action control. Ink-filled for primary, a hairline
- `Card` — Card  a flat, hairline-bordered surface. Compose with Card.Header, (compound: `Card.Header`, `Card.Body`, `Card.Footer`, `Card.Title`)
- `Checkbox` — Checkbox  a labelled checkbox. Checked state fills with ink.
- `Cluster` — Cluster  a horizontal, wrapping, vertically-centered flex row with gap.
- `Container` — Container  centers content and caps it at the layout max-width with
- `Divider` — Divider  a hairline rule for separating content. Renders an hr.
- `Eyebrow` — Eyebrow  a small uppercase monospace label that sits above a heading or
- `Field` — Field  a labelled form group that stacks a Field.Label, a control, and (compound: `Field.Label`, `Field.Help`, `Field.Error`)
- `Grid` — Grid  a responsive auto-fit grid (min column width 15rem) with gap.
- `Input` — Input  a single-line text field. Pair with Field for a label and help.
- `Kbd` — Kbd  renders a keyboard key cap. Use for shortcuts, e.g.  K.
- `Lede` — Lede  a larger, muted introductory paragraph that sets up the body copy
- `Menu` — Menu  a dropdown menu built on native details. Closes on outside
- `Modal` — Modal  a centered dialog on a dimmed backdrop, built on native dialog. (compound: `Modal.Header`, `Modal.Body`, `Modal.Footer`, `Modal.Title`)
- `Progress` — Progress  a determinate progress bar. value is a percentage (0100).
- `Radio` — Radio  a labelled radio button. Group several with the same name.
- `Segmented` — Segmented  a compact single-select control rendered as a row of pressable
- `Select` — Select  a styled native dropdown with a custom chevron. Put option
- `Spinner` — Spinner  an indeterminate loading indicator. Respects reduced-motion.
- `Stack` — Stack  a vertical flex column with consistent gap between children.
- `Switch` — Switch  an on/off toggle. Semantically a checkbox styled as a sliding
- `Table` — Table  a styled data table inside a rounded, horizontally-scrollable
- `Tabs` — Tabs  an accessible tabbed panel. Left/Right arrows move between tabs.
- `Textarea` — Textarea  a multi-line text field, vertically resizable.
- `Toast` — Toast  a single transient notification with a colored left rule. Usually
- `ToastProvider` — ToastProvider  wraps your app and renders the toast region. Call
- `Tooltip` — Tooltip  wraps its children and shows label on hover or keyboard focus.
