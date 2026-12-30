---
name: Lueur
description: One app for all your smart bulbs, whatever the brand, with care in every detail.
colors:
  night: "oklch(0.205 0.006 75)"
  night-sidebar: "oklch(0.18 0.006 75)"
  surface: "oklch(0.24 0.006 75)"
  surface-2: "oklch(0.26 0.006 75)"
  surface-hover: "oklch(0.29 0.006 75)"
  sunken: "oklch(0.18 0.006 75)"
  line: "oklch(0.31 0.006 75)"
  line-strong: "oklch(0.4 0.006 75)"
  text: "oklch(0.95 0.006 75)"
  text-2: "oklch(0.77 0.006 75)"
  text-3: "oklch(0.66 0.006 75)"
  ink: "oklch(0.93 0 0)"
  on-ink: "oklch(0.2 0 0)"
  filament-amber: "oklch(0.8 0.14 72)"
  filament-amber-text: "oklch(0.83 0.13 75)"
  active: "oklch(0.8 0.14 72)"
  active-text: "oklch(0.83 0.13 75)"
  select: "oklch(0.9 0 0)"
  focus: "oklch(0.8 0.14 72)"
  ok: "oklch(0.76 0.13 150)"
  danger: "oklch(0.72 0.16 27)"
  sky-high: "oklch(0.52 0.075 252)"
  sky-mid: "oklch(0.72 0.05 15)"
  sky-low: "oklch(0.87 0.085 75)"
  slat-high: "oklch(0.5 0.006 75)"
  slat-low: "oklch(0.38 0.006 75)"
  slat-gap: "oklch(0.24 0.006 75)"
  zone-left: "oklch(0.64 0.13 252)"
  zone-center: "oklch(0.74 0.12 175)"
  zone-right: "oklch(0.87 0.13 80)"
typography:
  title:
    fontFamily: "Hanken Grotesk"
    fontSize: "1.875rem"
    fontWeight: 700
    lineHeight: 1.1
    letterSpacing: "-0.024em"
  heading:
    fontFamily: "Hanken Grotesk"
    fontSize: "1rem"
    fontWeight: 600
  body:
    fontFamily: "Hanken Grotesk"
    fontSize: "0.875rem"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Hanken Grotesk"
    fontSize: "0.8125rem"
    fontWeight: 600
  caption:
    fontFamily: "Hanken Grotesk"
    fontSize: "0.75rem"
    fontWeight: 600
rounded:
  sm: "5px"
  md: "8px"
  lg: "14px"
  full: "999px"
spacing:
  s-1: "4px"
  s-2: "8px"
  s-3: "12px"
  s-4: "16px"
  s-5: "20px"
  s-6: "28px"
  s-7: "40px"
  s-8: "56px"
components:
  button:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.md}"
    padding: "0 12px"
    height: "28px"
  button-pressed:
    backgroundColor: "oklch(0.215 0.006 75)"
  button-primary:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.on-ink}"
    rounded: "{rounded.md}"
    padding: "0 12px"
    height: "28px"
  button-plain:
    backgroundColor: "transparent"
    textColor: "{colors.text-2}"
    rounded: "{rounded.md}"
    height: "28px"
  button-plain-hover:
    backgroundColor: "{colors.surface-hover}"
    textColor: "{colors.text}"
  button-danger:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.danger}"
    rounded: "{rounded.md}"
    height: "28px"
  button-sm:
    rounded: "6px"
    padding: "0 8px"
    height: "24px"
  input:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
    rounded: "{rounded.md}"
    padding: "0 8px"
    height: "28px"
  switch-off:
    backgroundColor: "{colors.line-strong}"
    rounded: "{rounded.full}"
    width: "34px"
    height: "20px"
  switch-on:
    backgroundColor: "{colors.filament-amber}"
    rounded: "{rounded.full}"
    width: "34px"
    height: "20px"
  segmented:
    backgroundColor: "{colors.sunken}"
    rounded: "{rounded.md}"
    padding: "2px"
  card:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.lg}"
  row:
    padding: "0 16px"
    height: "44px"
  nav-item:
    textColor: "{colors.text-2}"
    rounded: "{rounded.md}"
    padding: "0 8px"
    height: "36px"
  nav-item-active:
    backgroundColor: "{colors.surface}"
    textColor: "{colors.text}"
  effect-tile:
    backgroundColor: "{colors.surface}"
    rounded: "{rounded.lg}"
    padding: "8px"
  zone-badge:
    textColor: "#ffffff"
    rounded: "{rounded.full}"
    size: "15px"
---

# Design System: Lueur

## Overview

**Creative North Star: "The Dim Room"**

Lueur's window is a room with the lights off. Everything that is furniture
(the sidebar, the cards, the controls, the type) is a grey with a trace of
warmth, too little to read as a colour, so the only colour you see is light: the glow of a running effect, a bulb that is on,
the pools behind the Lighting view that show what each lamp is giving out.
The interface keeps quiet because what matters happens on the walls around
the screen, and it is often opened at night, between two games, in that same
dim room.

The system is quiet and smooth, in the manner of Apple's own apps: one even
typeface (Hanken Grotesk, a warm grotesque) at a desktop density, frosted cards that take on the
room's light, large titles, rounded corners. Polish comes from the details rather
than decoration: controls with a faint lit top edge and a real pressed state,
motion that is short and physical, numbers that line up. The window has one
theme, a dark one, made for the dim room it is opened in.

The window is drawn with GPUI, Zed's interface framework, in Rust
([zed-industries/gpui](https://github.com/zed-industries/gpui), from crates.io). Its
tokens live in `crates/lueur-gpui/src/theme.rs`, which is the source of
truth: the colours in OKLCH, as this file writes them, turned into sRGB,
and the spaces, corners and type sizes in pixels. The room plan's own colours (the zones, the floor, the walls) are in
`crates/lueur-gpui/src/views/room/colors.rs`, as only that page uses them.
The shared controls are in `crates/lueur-gpui/src/ui/`.

GPUI is not a browser, and a few effects this file describes are drawn
another way. Each place below says how; in short, there is no blur filter
(soft shadows and layered draws stand in), no colour blend mode (a colour
is laid over a picture, half seen), and no native colour picker (a palette
and a hue slider).

**Key Characteristics:**
- Quiet chrome: greys with a trace of the filament's warmth (chroma
  0.006), never enough to read as a colour; amber is the one colour.
- Amber always means light. Neutral ink means "picked". Red means error or
  destruction. Nothing is ever told by colour alone.
- Hanken Grotesk, 14px body, desktop density (28px controls, 44px rows), a
  30px large title per page.
- Frosted cards over the room's light: its glow on Lighting, its photograph
  elsewhere.
- Depth from hairlines and soft contact shadows, never from heavy drop shadows.
- Short, eased motion (140 ms) and reduced motion honoured everywhere.
- The bulbs' real colours appear as content (backdrop, glows, effect previews),
  never as chrome.

## Colors

A grey room lit by one warm filament, with three plan zone hues kept for
the floor plan alone. All values are OKLCH. Every chrome grey leans to the
filament by a hair (chroma 0.006 at hue 75, `warm()` in `theme.rs`): pure
neutrals read as a default dark theme, and these read as a room. White,
the ink button and what is laid over other colours stay pure.

### Primary
- **Filament Amber** (`filament-amber`): the colour of light itself.
  Switches that are on, the selected nav icon, a bulb's lamp dot, the
  selection on the plan, text selection, the caret. **Filament Amber Text**
  is its slightly lighter sibling for amber words.
- **Active Amber** (`active`, `active-text`): the state ring of something
  running (an effect tile playing, a mood applied), tuned for 3:1 against
  every surface. Its soft wash (16 % alpha) backs amber text at 4.5:1.
- **Focus Amber** (`focus`): the keyboard focus outline, amber like the rest
  of the chrome, 3:1 on every surface.

### Secondary
- **Plan zones** (`zone-left` blue, `zone-center` teal, `zone-right`
  orange): which part of the screen a light mirrors. Each is a step apart in
  lightness so they stay distinct with red-green colour blindness, and each
  zone also carries a letter. No red, because red reads as an error. Used on
  the Room page and zone badges only.

### Neutral
- **Night** (`night`): the page behind everything.
- **Sidebar Grey** (`night-sidebar`): one step darker than
  the page, so the navigation recedes. The navigation itself is frosted
  (`sidebar-material`, that grey at about 73 % over the room's light).
- **Surface** (`surface`): cards, rows, fields, popovers.
  `surface-2`, `surface-hover` and `sunken` are single steps around it for
  disabled fills, hover and recessed wells (effect previews, the plan).
- **Lines** (`line`, `line-strong`): row dividers and control edges.
- **Text** (`text`, `text-2`, `text-3`): primary, secondary, tertiary ink.
  Group titles and hints sit on `text-3`.
- **Ink** (`ink`, `on-ink`): the near-white primary button. **Select** (`select`) is the neutral ink of a target
  or selection ("picked", not "running").
- **OK / Danger** (`ok`, `danger`): success and errors or destructive actions,
  nothing else.

### Named Rules
**The Amber Means Light Rule.** Amber marks only something giving light now,
or waiting on you. A choice, a selection or a target is shown in neutral ink
(`select`), so "picked" never reads as "running".

**The Never Colour Alone Rule.** A running state also carries a lamp dot or
words ("Playing"); a picked one a tick or an edge; a plan zone a letter.

## Typography

**Body Font:** Hanken Grotesk (SIL OFL), in four static weights (Regular,
Medium, SemiBold, Bold) cut from its variable font and built into the
executable from `crates/lueur-gpui/assets/fonts/`, loaded before the splash
or the window draws a word (`load_fonts` in `app.rs`). Nothing is fetched
from the network. It replaced Inter: warmer, less seen everywhere, with
lower lowercase, so the scale sits one step above Inter's (14px body).

**Character:** smooth and even, close to the faces of Apple's own apps, and
the same on Windows, macOS and Linux rather than each platform's face.
Hierarchy comes from size and weight steps, never a second family.

**Icons:** Iconoir (MIT), a soft round stroke that matches the face's
warmth, as SVG files in `crates/lueur-gpui/assets/icons/`, each named by its
role in the interface (`bulb`, `screen`, `trash`…) in three weights, and
always drawn through `ui::icon()`. Regular is Iconoir's stroke at 1.6 (1.5
blurs at 100 % scale), bold at 2 for 12px and below, and fill is Iconoir's
solid glyph where it has one, the bold one otherwise; the current page in
the sidebar takes it. Iconoir has no power symbol: `power` is drawn in its
grid and stroke, and so are `up`, `down`, `stop` and `blinds`, for the
curtains.

### Hierarchy
- **Title** (600, 30px, line-height 1.1): the one large page
  title per view ("Lighting", "Room"), as on the platforms' own apps.
- **Section heading** (600, 16px, `text`), the same on every page: the shelves of a page ("Scenes",
  "Lights", "Screen"), starting on the left edge of the cards under them,
  with more room above (28px) than below (12px). Sub-
  headings under a heading ("Still", "Animated") step down to 14px `text-2`.
- **Heading** (600, 16px): the app name in the sidebar, dialog titles.
- **Name** (500, 14px, `text`): what a thing is called, a light, a bulb, a
  mode, a scene, a row.
- **Body** (400, 14px, 1.45): rows, fields, nav; buttons and text actions
  at 500.
- **Label** (600, 13px): small buttons, tooltips at 400.
- **Caption** (600, 12px): count badges and the tiniest metadata.

### Named Rules
**The Two Heavy Things Rule.** Only the page's title and its section
headings are semibold, and nothing is bold. A name is medium, a sentence
regular. When every name, link and heading was heavy, nothing led the eye.

**The Lined-Up Numbers Rule.** Every changing number (percentages, minutes,
degrees, addresses) uses tabular figures, so values don't jitter as they
change. GPUI does not turn on tabular figures yet; meanwhile a
slider's value keeps a minimum width, so the track does not move as the
number changes.

## Layout

A 200px sidebar on the left (60px, icons only, once the window is 1100px wide
or less), the page on the right in a single scroll
column, max 820px wide, padded 28px top and bottom and 40px on the sides
(same room below as above, so a page that fits never scrolls a few pixels).
The GPUI sidebar is 220px wide for now and does not fold yet.
The Room page breaks the column: the plan takes the width and an inspector
column, 296px, sits on its right, on the page's ground like any other cards,
under the same title line and with the plan's top edge. It is never a panel
against the window's edge. With nothing selected it lists the lights (a zone
mark, the name, the zone in words, a lamp dot when the bulb is missing), the
curtains when there are some (their brand under the name), the
screen and the walls (paint, then the corners folded away), each as a card
of rows with its own *add*. A pick opens the object in its place, behind a
back link. The column scrolls on its own, without a bar: the edge where more
is hidden fades out.

Pages stack **groups**: a section heading, 12px, then a card. Groups are
28px apart. Inside a card, rows are 44px minimum, padded 16px, split by 1px
hairlines; the control sits on the right in a column of at most 320px or half
the row, wider only when what it holds needs it (three long French choices).
The Lighting page is the one exception to the 820px column: up to
1240px wide, its lights and scenes sit on the left and the settings of the
whole room or of the light opened on the right once the window is 1200px wide, one column below
that. Its mode grids count their columns from the room they have: four in the
single column, three beside the lights, at 8px gaps. Fewer and larger
tiles, because a photograph 130px wide showed nothing of its room.

Spacing comes from an 8-step scale (4, 8, 12, 16, 20, 28, 40, 56). The window
is never narrower than 960 × 640, so there are no mobile breakpoints.

## Elevation & Depth

**The One Edge Rule.** A thing has one way of standing off the ground. A
card or a tile is an opaque `surface` fill, a step lighter than the page,
with no ring around it: rings around cards, tiles and pictures made boxes
inside boxes. A control (button, field, select) has a 1px `line` edge and a
lit top edge. Only what floats (tooltips, menus) has both an edge and a
shadow. A border around a card always says something: the amber ring of
what plays, the ink edge of what is picked, a dashed ring, the focus ring.
Rows inside a card part with a `separator` hairline.

Cards were once a translucent material over the room's photograph. GPUI
has no backdrop blur, so the picture showed through as a brown haze behind
the settings; the cards are opaque now, and the room's light stays in the
margins around them.

A hybrid of tonal layering and hairlines. Surfaces are nearly flat; what
lifts them is a 1px edge (`line`, or `separator` on a card) and, for what
needs it, a short, soft shadow. Only floating things (tooltips, menus,
toasts) get a longer shadow.

### Shadow Vocabulary
The stylesheet of the Tauri version named five shadows. The GPUI controls
in `ui/` draw them with borders and GPUI's own small and large shadows for
now:
- **Control edge:** the 1px `line` border of buttons, fields and selects;
  the segmented thumb takes the small shadow.
- **Control highlight:** the lit top edge of a raised control, a 1px
  inset shadow of `highlight` (`ui::lit_edge`), gone while it is held down.
- **Card edge:** none; a card is its fill.
- **Float:** the large shadow, for tooltips and menus.
- **Thumb / knob:** the small shadow on slider thumbs.

### Named Rules
**The One Flourish Rule.** The lamp dot's glow (a shadow blurred to its own
size) is Lueur's one decorative effect in the chrome. Real glows belong to
content: the Lighting backdrop and the plan's light pools.

## Shapes

Gently rounded and consistent, from three tokens: 5px (`R_SM`) for small
inner parts, 8px (`R_MD`) for controls and nav items, 14px (`R_LG`) for
cards and tiles, full round for
switches, lamp dots, zone badges and slider thumbs. The logo is a squircle
tile (112/480 radius). No sharp corners and no pill-shaped buttons.

## Components

The shared controls are in `crates/lueur-gpui/src/ui/` (button, switch,
row, card and icon in `mod.rs`, the segmented control and the select in
`choice.rs`, the slider in `slider.rs`, the text field in `input.rs`); the
buttons and pieces only one page uses are in that page's `controls.rs`.
A part that moves (a switch's knob, a segmented thumb) slides to its new
place: `ui/motion.rs` remembers what each control last showed, since GPUI
redraws a control in its new state at once. A hover fill fades in and out
in 140 ms: it is a layer inside the control that follows the pointer
(`ui/wash.rs`), and steps aside while the control is held down. Both stand
still under reduced motion.

### Buttons
Tactile and discreet: physical to the touch, never asking for attention.
- **Shape:** 8px radius, 28px high, 12px padding, 500 weight.
- **Default:** `surface-2` with the control edge and the lit top edge.
- **Primary:** ink with `on-ink` text; one per view at most.
- **Plain:** transparent, `text-2`; hover fills `surface-hover`.
- **Danger:** `text-2` at rest, `danger` text on hover or focus.
- **Hover / Pressed:** hover fills `surface-hover` (`ink-hover` on the
  primary). Held down, a button sinks: `surface-pressed`, a step under the
  page, without its lit edge (`ink-pressed` on the primary).
- **Icon button:** 28 × 28, the glyph alone, always with a tooltip and a
  name for screen readers.

### Switch
34 × 20px track, 16px white knob. Off is `line-strong`; on is Filament
Amber. The knob slides to its side in 220 ms, and stands there at once
under reduced motion or when the page opens.

### Segmented control
A `sunken` well with 2px padding and a raised thumb (`surface-2`, lit top
edge) that slides under the words to the choice taken, in 220 ms. Labels
`text-2`, the chosen one `text` at 500.

### Slider
4px track filled with `text-2` up to the value, `line` beyond; an 18px
round white thumb with the small shadow. The value stands on the track's
line, at its right. Focus draws the amber ring around the control.

A curtain is a slider too, drawn as what it moves (`ui/shade.rs`): a window
of daylight (`sky-high`, `sky-mid`, `sky-low`) and a shutter of slats
(`slat-high` to `slat-low`) pulled by the rail at its foot, which slides to
its place in 220 ms. The warm horizon is light, as amber is, and only shows
as far as the curtain lets it in. Beside it, open, stop and close are one
raised piece as high as the window. A dashed frame without daylight says
that nobody knows where the curtain is.

The warmth and the hue are sliders whose track is the gradient they choose
along (`gradient_slider` in `views/lighting/controls.rs`). GPUI has no
native colour picker, so a colour of one's own is a palette and, under it,
the hue slider.

### Cards / Rows
- **Corner Style:** 14px.
- **Background:** `surface`, opaque, with no ring.
- **Rows:** 44px min, 16px horizontal padding, 20px gap, hairline between
  rows; optional ⓘ tip that opens a floating bubble (max 280px).

### Inputs / Fields
28px, 8px radius, `surface` fill with the control edge. Focus outline sits
on the field's own edge (offset 0). Selects take the raised control look with
a drawn double chevron.

### Navigation
A frosted column (`sidebar-material`, the sidebar grey at 78 %) over the
room's light, which runs under it, parted from the page by a separator
hairline. At its head the mark, 24px, and the name, on the same x as the
nav icons. Sidebar items 36px high, 8px radius, icon plus
label. Hover fills `surface-hover`; the active page is a `surface` fill,
without a ring, with its icon in Filament Amber. Count badges are grey
pills. The pages of the room (Lighting, Room, Bulbs, Share) stack at the
top; Settings sits alone at the foot of the column. In a window 1100px wide or less the column folds to 60px: icons
alone, each still named in its tooltip and for screen readers, the logo
without the name, and a count badge as a small pill on its icon's corner.
In GPUI the column does not fold yet.

### The room's photographs (signature)
The Lighting page shows its modes as photographs of one room (white wall,
oak sideboard, a table lamp, a floor lamp, a television), each under one
light: every mood and show, `screen` for the mode that follows the screen,
`off` for the lights out, and `custom`, neutral white, which a light set by
hand tints with its colour. GPUI has no colour blend mode, so the tint is
the light's colour laid over the neutral room, half seen, rather than the
room taking its hue. They are content, so they keep their own colours. Generated once, locally, they ship as 960px WebP files (about
130 KB in all) in `crates/lueur-gpui/assets/modes/`, built into the
executable, and are looked up in `picture_of()` in
`crates/lueur-gpui/src/views/lighting/model.rs`.

**The Picture Earns Its Place Rule.** A photograph is shown only where it
tells something: what a choice will do to the room (the mode tiles, the
scenes) or where the user stands (the getting-started card, whose room is
dark until there are bulbs, lit softly once they are in, then following
the screen). Never as decoration over a section of settings or an empty
list: behind the pages only the room's light is left, with no shape of
the room in it (see *Room backdrop*).

**The Framed Picture Rule.** A photograph always sits inside a card like
every other on the page: 6px of card around it, 8px corners, no hairline
(the card's fill frames it), and its name on the card beneath it. Nothing is written over a
picture, and no picture bleeds to a card's edge. A page full of bare
photographs reads as a wall of thumbnails, not an interface.

- **Mode tile.** Four to a row, three beside the lights; every picture in
  a grid is as high as a single column's (56 % of its
  width), the natural light's too, though it spans two columns (a whole
  row of three), and the screen's and the music's, which span two of four
  so the six animated modes fill their rows. The tile's name is medium,
  never bold. Playing on
  every light picked: a 2px Active Amber ring, an edge the colour need not
  carry alone; on
  some of them, a dashed ring, with their names on hover. A playing animated
  mode's picture drifts slowly closer (8s); a pending one breathes; both
  stand still under reduced motion.
- **Scene card.** The pictures of what its lights do side by side (up to
  three, 48px high), its name beneath, the same amber ring while the room
  shows it, and a small round delete mark on hover or focus. With no scene
  yet, the place one goes shows the same pictures of what the lights do
  now: what the first scene will keep, before it is named. The section's
  heading folds it away and back, with a turning chevron and, folded, the
  number of scenes; the choice is kept.

### Light card
Each light on the Lighting page: a disc of the light it gives (its white or
colour, fainter as it dims, the gradient of its effect, a hollow ring while
off, dashed with no bulb), its name, a line saying what it does and how
bright, and its own switch, as on a wall. A lit light washes its own card
in its colour, lightened so that amber stays gold instead of turning
brown on grey, strongest behind the disc and gone by 45 % of the card's
width, deeper as it brightens; the disc glows in the same colour, to its
own size: the card looks lit by its bulb. What a bulb gives is content, so this is not amber as accent. The card does one thing, show and
switch its light: it is never also a selector. Above the cards, the section
head says how many lights shine ("2 of 3 on") and holds two named buttons,
the sleep timer and *All off* / *All on*; a function behind a bare icon is
one nobody finds.

### Whole room or one light
A click on a light's card opens the settings of that light alone; the card
takes a neutral ink edge, never amber, and a second click, or *Whole room*
with its back arrow over the settings, goes back to the whole room. The
settings are headed by what they go to (*Whole room*, or the light's name
and disc), what it does now, and, for the whole room, one line saying a
light can be set alone. Settings go to one light or to all of them, as on
the bulbs' own apps: a handful picked by hand was not understood. With a
single light there is nothing to open, and its name stands alone. The
Devices page
shows the room's lights as the same cards, one per row, with the bulb each
one has and its name to change in place.

### Lamp dot (signature)
A 7px Filament Amber dot with a glow of its own size: something giving
light now, or waiting on you. The status vocabulary across the app.

### Backdrop (signature)
Behind the Lighting view, one soft pool of colour per light, placed where the
light stands relative to the screen and tinted with the frames its bulb is
receiving, soft as in a room at night (strength 0.7, saturation 1.15).
A pool is a small bright core in a short halo, so it reads as a lamp and
never stains half the page brown. Still under reduced motion. GPUI has neither a shader
for the page nor a blur filter: each pool is the soft shadow of a round
shape, which GPUI blurs as a Gaussian bell, laid over the ground rather
than added to it as light (`crates/lueur-gpui/src/views/lighting/backdrop.rs`).

### Room backdrop (signature)
Behind every page but Lighting (which has its glow pools), the light of
the room as its lights make it now: the look most of them share, almost
nothing when they are off, a light set by hand tinting the neutral one.
It is light alone, not a picture: each photograph is kept as a small copy
blurred until no object can be told (`assets/modes/soft/`), of which only
the bright parts are drawn, so the television and the lamp leave the
ground plain. It sits at the top of the window, under the navigation too,
and is gone by 48 % of the window's height. It is dimmed until `text-3`
keeps 4.6:1 over its brightest place. `RoomBackdrop` in
`views/lighting/backdrop.rs` draws it, once. When the lights change it
dissolves into the new room over 700 ms, at once under reduced motion.

It replaced the photograph itself, drawn out of focus at 0.62 under
translucent cards: without a real blur it was a brown picture behind the
settings, cut off by the sidebar.

### Room plan (signature)
A dotted-grid well with a dark floor and light walls; draggable corners, a
screen bar with its viewing cone toward "You", and light pins with a pool in
the colour of the zone they mirror and a dashed line to the screen edge
they follow.

## Do's and Don'ts

### Do:
- **Do** take every value from the tokens in
  `crates/lueur-gpui/src/theme.rs`, and define any new one there, in
  `Theme::dark()`, the window's one theme.
- **Do** keep chrome greys at the one trace of warmth `warm()` gives
  them, no more; colour enters only as light.
- **Do** pair every state colour with a lamp, a word, a tick, an edge or a
  letter.
- **Do** keep motion short and eased (GPUI's `ease_in_out`): 140 ms for
  state changes, 220 ms for travelling parts (knobs, thumbs), 200 ms for a
  view entering. GPUI changes a state at once unless an animation is
  written for it (`with_animation`), so most of these are still immediate
  in the GPUI window.
- **Do** give every looping animation a still alternative, taken when
  `cx.reduce_motion()` is true. GPUI does not read the system's setting
  itself: `app::follow_reduced_motion` does, on Windows ("Show animations
  in Windows"); macOS and Linux are not read yet.
- **Do** use tabular figures for any number that changes.

### Don't:
- **Don't** use amber for a selection, a target or a primary button: amber
  means light.
- **Don't** introduce a second accent colour, a second typeface, another
  icon family or an icon font.
- **Don't** use red for anything but errors and destructive actions,
  including on the plan.
- **Don't** let a bulb's real colour tint the chrome; it belongs in previews,
  pools and dots.
- **Don't** flash: anything that blinks in the UI respects the same
  photosensitivity limits as the lights.
