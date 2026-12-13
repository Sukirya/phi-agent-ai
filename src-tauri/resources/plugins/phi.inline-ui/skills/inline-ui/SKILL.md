---
name: inline-ui
description: Full reference for inline UI blocks: layout vocabulary, components, icons, state, expressions, interaction, SVG diagrams, table charts, rich visual frames and worked examples. Load when a reply needs a rich or interactive visual.
invocation: model
---

# Inline UI — full reference

Use the `html` fence. The host renders an allowlisted subset with the app's
design system. Routine prose stays Markdown; use a block for a requested
visual, a chart, a diagram, a calculator, a decision form or a hands-on
explanation. One block is normally enough, ideally under 150 lines.

## Layout

Compose with four primitives. Do not try to position elements with CSS.

- `ui-col` — vertical stack; children keep a consistent gap.
- `ui-row` — horizontal row; wraps by default. Put `ui-spacer` between items
  to push them apart.
- `ui-box` — flex container, a column by default. Add `data-dir="row"` for a
  row, and `data-pad`, `data-bg`, `data-border` or `data-radius` for a panel.
- `ui-grid` — equal columns. `data-cols="1"` to `"6"`; without it the grid
  auto-fits and collapses on narrow screens.

Layout attributes (all optional, token-sized):

- `data-gap="0"`–`"6"` and `data-pad="0"`–`"6"` — 0, 4, 8, 12, 16, 24, 32 px.
- `data-align="start|center|end|stretch"` and
  `data-justify="start|center|end|between"`.
- `data-wrap="nowrap"`, `data-dir="row"`, `data-flex="1"`–`"4"` (let a child
  grow), `data-width="full|auto"`.
- `data-bg="soft|surface|inset|info|ok|warn|danger|accent"`, `data-border`,
  `data-radius="sm|md|lg|xl|full"`.
- Text: `data-tone="ink|muted|faint|accent|info|ok|warn|danger|purple|pink|chart1…chart8"`,
  `data-size="xs|sm|md|lg|xl|2xl"`, `data-weight="normal|medium|semibold"`,
  `data-text-align="left|center|right"`. Classes `ui-muted` and `ui-num` are
  available for secondary text and right-aligned numbers.

Use normal heading levels for structure: `h2` for a section, `h3` for a card
title. Keep prose in `p`, captions in `small` or `figcaption`.

## Components

- `ui-card` — bordered panel. `ui-callout` plus one of `ui-info`, `ui-ok`,
  `ui-warn`, `ui-danger` — tinted notice.
- `ui-spacer` — fills free space in a row; `ui-divider` — a hairline between
  blocks.
- `<span class="ui-icon" data-icon="check"></span>` — a small host icon. Use
  `data-size="sm|md|lg|xl"` and `data-tone` as on text. Names:
  `alert-triangle`, `arrow-right`, `bike`, `book-open`, `calendar`, `camera`,
  `check`, `chevron-right`, `circle-check`, `clock`, `external-link`,
  `file-text`, `heart`, `info`, `lightbulb`, `map-pin`, `minus`, `play`,
  `plus`, `search`, `settings`, `shield-check`, `sparkles`, `star`, `wrench`,
  `x`. Icons are decorative, so keep the meaning in the text or in
  `aria-label`.
- `ui-metrics` containing `ui-metric` blocks: `<strong>` is the big value,
  `<span>` the small label.
- `ui-badge` plus a tone class (`ui-info`, `ui-ok`, `ui-warn`, `ui-danger`) —
  pill tag.
- `<ol class="ui-steps">` with `<li data-state="done|current|todo"><strong>…</strong><span>…</span></li>`
  — plan or timeline.
- `<dl class="ui-kv">` — compact key/value rows. `ui-chips` — a row of small
  buttons.
- Native `details`/`summary`, `progress value max`, `meter`, headings, lists,
  tables, `blockquote`, `pre`/`code`, `figure`/`figcaption` are styled already.
- Images: `<figure class="ui-figure"><img src="https://…" alt="…" data-fit="cover|contain"><figcaption class="ui-caption">…</figcaption></figure>`.
  Use only an `https` URL that the user or a tool gave in this conversation;
  never invent one. Always write `alt`, and put images in a grid or row when
  there is more than one. A caption should say what to look at.
- `ui-carousel` — a horizontal scrolling row for photos or cards;
  `data-item="sm|md|lg"` sets each item's width (160, 220 or 300 px).

## SVG

Draw diagrams with inline SVG: `svg` with a `viewBox`, then `g`, `path`,
`rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `text`. Draw on a
viewBox about 240–600 units wide, use font sizes 12–20, and give the `svg` a
`role="img"` and a short `aria-label`.

- Shape attributes accept `{{ expressions }}`, so a drawing can follow state:
  `<circle cx="{{ 26 + gear * 40 }}" r="8" fill="info"></circle>`.
- Colors may be host tokens: `ink`, `muted`, `faint`, `surface`, `accent`,
  `info`, `ok`, `warn`, `danger`, `purple`, `pink`, `chart1`…`chart8`; or
  plain hex/rgb. `fill="none"` draws an outline only.
- `data-ui-show="expression"` works on SVG groups and shapes too.
- Do not use `defs`, gradients, filters, images, ids or styles inside SVG.

## Charts and rich visual blocks

A table with `class="ui-chart"` and `data-type="line|bar|area"` renders as a
chart. The first column supplies labels; the header row names the series:

```html
<table class="ui-chart" data-type="line">
  <caption>Revenue by week</caption>
  <thead><tr><th>Week</th><th>Revenue</th><th>Plan</th></tr></thead>
  <tbody>
    <tr><td>W1</td><td>10.2k</td><td>11k</td></tr>
    <tr><td>W2</td><td>12.4k</td><td>12k</td></tr>
  </tbody>
</table>
```

When the explanation needs a custom visual the vocabulary cannot express — a
poster, a freeform annotated figure, a CSS drawing — wrap ordinary HTML and
CSS in an inert template:

```html
<template data-ui-rich>
  <style>
    .poster { padding: 24px; border-radius: 16px;
      background: linear-gradient(135deg, #fee2e2, #fff); }
  </style>
  <div class="poster">
    <h2>Inside a 7-speed bike</h2>
    <p>A custom visual that the host components cannot compose.</p>
  </div>
</template>
```

The host renders it in an isolated, script-disabled frame. Inline `style`,
`<style>` and normal HTML work; JavaScript, forms, nested iframes, external
stylesheets, event attributes and `javascript:` URLs are removed, and the
frame has no network access except https images. Use the design tokens
(`var(--text-primary)`, `var(--text-muted)`, `var(--accent)`,
`var(--bg-subtle)`, `var(--border-soft)`, `var(--chart-1)`…) so the block
matches the app. Prefer the host vocabulary; reach for a rich block only when
the layout is genuinely custom, and keep it static — `data-ui-*` bindings do
not run inside the frame.

## State

Declare the block's state once, at the top, with a JSON data island. It is
data, never executed:

```html
<script type="application/json" data-ui-state>{"guests": 4, "got": [],
  "items": [{"name": "spaghetti", "qty": 400, "unit": " g"}]}</script>
```

If you prefer not to write a script tag, the same thing works as
`<template data-ui-state='{"guests": 4, "got": []}'></template>`.

- Plain JSON object; keys are identifiers (`guests`, `got`, `items`).
- `{{ guests }}`, `{{ got }}` and `{{ $guests }}` all read the same value.
- State belongs to the block and survives transcript refreshes while the app
  is open. A different block starts fresh.
- You may assign to a name that is not declared; it starts as `null`.

## Expressions

`{{ expression }}` works in text and in these attributes: `value`, `max`,
`min`, `step`, `href`, `src`, `title`, `aria-label`, `placeholder`,
`data-ui-send`, `data-ui-copy`, plus SVG shape attributes. Expressions are a
small, familiar subset:

- Numbers, strings (`"text"`), `true`, `false`, `null`, arrays `[a, b]`.
- `+ - * / %`, comparisons `== != < <= > >=`, `&& || !`, ternary
  `condition ? a : b`, parentheses.
- Member access `item.name` and indexing `rows[0]`. On an array, `items.amount`
  extracts that field from every item: `sum(items.amount)`.
- No method calls, no user-defined functions, no statements. Anything else
  renders as written.

Functions:

- Lists: `count(list)`, `join(list, sep?)`, `filter(list, field, op, value)`,
  `sort(list, field, dir?)`, `includes(list, value)`, `toggle(list, value)`,
  `append(list, value)`, `removeAt(list, index)`, `at(list, index)`,
  `range(n)`.
- Numbers: `sum(list)`, `avg(list)`, `min(list)`, `max(list)`,
  `round(n, digits?)`, `abs(n)`, `floor(n)`, `ceil(n)`, `clamp(n, min, max)`,
  `format(n, style?)` with style `"compact"`, `"percent"` or `"currency"`.
- Text: `upper(text)`, `lower(text)`, `plural(n, one, many)`,
  `default(value, fallback)`.

`filter` operators: `== != > < >= <= contains`.

## Interaction

- Give every control a `<label>`; when a visible label would clutter the
  layout, use `aria-label="…"` instead.
- `<input data-ui-bind="name">`, `<textarea data-ui-bind="notes">`,
  `<select data-ui-bind="pace">…</select>` — two-way binding. Use
  `type="number"` / `type="range"` for numbers, `type="checkbox"` for booleans,
  and `type="radio"` with the same `data-ui-bind` and a `value` for one choice.
- `<button data-ui-set="guests = clamp(guests + 1, 1, 20)">+</button>` — change
  state. Separate several assignments with `;`.
- `<button data-ui-send="Continue for {{ guests }} guests">Go</button>` — send
  that message to you. It is evaluated when clicked.
- `<button data-ui-copy="{{ join(got, ', ') }}">Copy</button>` — copy text.
- `data-ui-show="expression"` hides an element while the expression is falsy
  (also accepted: `data-ui-if`).
- `<form>…<button type="submit">Plan it</button></form>` — on submit, the host
  sends every named field as `Label: value` lines. Wrap each control in its
  `<label>`; use `<fieldset><legend>` for a radio group.
- `<a href="https://…">` opens in the user's browser.

Repeat markup with a template:

```html
<template data-ui-each="items" data-ui-as="item">
  <div><button data-ui-set="got = toggle(got, item.name)">
    {{ includes(got, item.name) ? "✓" : "○" }} {{ item.name }}
  </button></div>
</template>
```

Inside the template, `item` (or your `data-ui-as` name) and `index` are
available to expressions. Keep lists under 200 rows.

A button with no `data-ui-*` action is inert and disabled: never rely on a
bare button.

## Rules

- When useful, use at most one interface block, ideally under 150 lines.
  Keep labels short and numbers real.
- Prefer prose and Markdown for routine answers. Use UI for requested visuals
  or meaningful interaction, not as decoration around every summary or list.
- Never claim the app cannot render HTML, charts, diagrams or interactive
  controls. Do not refer the user to a separate page for something an inline
  block can show.
- Everything the user reads must be in the user's language.
- In a normal block: no `<style>`, no scripts except the JSON state island, no
  iframes, no objects, no event attributes, no inline `style`, and no classes
  outside the list above. They are removed before rendering.
- Prefer the `html` fence. A top-level line that starts with a complete HTML
  tag also renders as a block, but mixed inline markup in prose may stay
  literal, so the fence is the reliable form.
- Do not put secrets in state. It stays on the user's machine unless the user
  submits the form or you send a message that includes it.
- The state island must be the first element and valid JSON; if it is missing
  or invalid, the block starts with empty state.

## Example: a visual explanation

This is the shape a "how does a 7-speed bike work" answer takes: a heading, a
parts table, a small SVG diagram and a slider that changes the diagram and the
computed numbers. Use the same pattern for mechanisms, anatomy, layouts and
other things the reader would otherwise have to picture.

```html
<script type="application/json" data-ui-state>{"gear": 3, "rpm": 80,
  "teeth": [28, 24, 21, 18, 16, 14, 12]}</script>
<div class="ui-col" data-gap="3">
  <div class="ui-col" data-gap="1">
    <h2 data-size="xl">Inside a 7-speed bike</h2>
    <p class="ui-muted">One chainring at the front, seven sprockets at the back
      and a derailleur that moves the chain between them.</p>
  </div>
  <div class="ui-grid" data-cols="2">
    <div class="ui-card">
      <h3>The main parts</h3>
      <table>
        <thead><tr><th>Part</th><th>What it does</th></tr></thead>
        <tbody>
          <tr><td>Chainring</td><td>The single front gear</td></tr>
          <tr><td>Rear sprockets</td><td>Seven sizes, so seven ratios</td></tr>
          <tr><td>Derailleur</td><td>Moves the chain across the sprockets</td></tr>
        </tbody>
      </table>
    </div>
    <div class="ui-card" data-bg="soft">
      <h3>Gear {{ gear }} of 7</h3>
      <svg viewBox="0 0 320 112" role="img" aria-label="Seven rear sprockets">
        <circle cx="26" cy="52" r="{{ 6 + teeth[0] * 0.55 }}" fill="{{ gear == 1 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="71" cy="52" r="{{ 6 + teeth[1] * 0.55 }}" fill="{{ gear == 2 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="116" cy="52" r="{{ 6 + teeth[2] * 0.55 }}" fill="{{ gear == 3 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="161" cy="52" r="{{ 6 + teeth[3] * 0.55 }}" fill="{{ gear == 4 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="206" cy="52" r="{{ 6 + teeth[4] * 0.55 }}" fill="{{ gear == 5 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="251" cy="52" r="{{ 6 + teeth[5] * 0.55 }}" fill="{{ gear == 6 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <circle cx="296" cy="52" r="{{ 6 + teeth[6] * 0.55 }}" fill="{{ gear == 7 ? 'info' : 'surface' }}" stroke="faint" stroke-width="2"></circle>
        <text x="26" y="104" font-size="11" text-anchor="middle" fill="muted">{{ teeth[0] }}T</text>
        <text x="116" y="104" font-size="11" text-anchor="middle" fill="muted">{{ teeth[2] }}T</text>
        <text x="296" y="104" font-size="11" text-anchor="middle" fill="muted">{{ teeth[6] }}T</text>
      </svg>
      <input type="range" data-ui-bind="gear" min="1" max="7" step="1">
      <p class="ui-muted">Gear ratio {{ round(40 / teeth[gear - 1], 2) }} : 1.
        At {{ rpm }} rpm that is {{ round(rpm * (40 / teeth[gear - 1]) * 2.1 * 60 / 1000, 1) }} km/h.</p>
    </div>
  </div>
  <p class="ui-muted" data-size="sm">Small sprockets make each pedal stroke go
    further; big ones make hills easier.</p>
</div>
```

## Example: metrics, callout and chart

```html
<div class="ui-metrics">
  <div class="ui-metric"><strong>1,284</strong><span>Orders</span></div>
  <div class="ui-metric"><strong>{{ format(48210, "currency") }}</strong><span>Revenue</span></div>
  <div class="ui-metric"><strong>{{ format(37.5, "percent") }}</strong><span>Conversion</span></div>
</div>
<div class="ui-callout ui-warn">
  <strong>North is behind plan.</strong> Two stores reported late.
</div>
<table class="ui-chart" data-type="line">
  <caption>Revenue by week</caption>
  <thead><tr><th>Week</th><th>Revenue</th><th>Plan</th></tr></thead>
  <tbody>
    <tr><td>W1</td><td>10.2k</td><td>11k</td></tr>
    <tr><td>W2</td><td>12.4k</td><td>12k</td></tr>
    <tr><td>W3</td><td>11.8k</td><td>13k</td></tr>
  </tbody>
</table>
```

## Example: a decision form

```html
<script type="application/json" data-ui-state>{"pace": "Relaxed", "food": false, "museums": false}</script>
<form>
  <label>Pace
    <select name="Pace" data-ui-bind="pace">
      <option value="Relaxed">Relaxed</option>
      <option value="Packed">Packed</option>
    </select>
  </label>
  <fieldset>
    <legend>Interests</legend>
    <label><input type="checkbox" name="Food" value="food" data-ui-bind="food"> Food</label>
    <label><input type="checkbox" name="Museums" value="museums" data-ui-bind="museums"> Museums</label>
  </fieldset>
  <label>Notes <textarea name="Notes" placeholder="Anything to include?"></textarea></label>
  <button type="submit">Plan my trip</button>
</form>
<p class="ui-muted">Currently: {{ pace }}, food {{ food ? "included" : "skipped" }}</p>
```

Declare a default for every bound control so the first render and the
submitted form agree.
