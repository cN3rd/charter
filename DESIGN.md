---
name: Charter
description: A graphite charting work surface with coral editing identity and colour-keyed controls.
colors:
  bg-0: "#111214"
  bg-1: "#17181a"
  bg-2: "#1c1d20"
  bg-3: "#232427"
  bg-4: "#2c2d31"
  bg-5: "#37383d"
  line: "#2c2d31"
  line-2: "#3d3f44"
  text: "#e9eaec"
  text-2: "#a3a6ad"
  text-3: "#6f737b"
  coral: "#e8616f"
  coral-fill: "#cc4555"
  on-coral: "#ffffff"
  aqua: "#40d2e4"
  green: "#5fdc8f"
  yellow: "#ffd23f"
  lilac: "#b89cf0"
  orange: "#ff9a3c"
  red: "#e5484d"
  note-tap: "#6eaaff"
  note-hold: "#3c64aa"
  note-mine: "#eb5a5a"
  note-selected: "#c8e0ff"
typography:
  display:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "30px"
    fontWeight: 500
    lineHeight: 1
    letterSpacing: "-.02em"
  headline:
    fontFamily: "Figtree, system-ui, sans-serif"
    fontSize: "32px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-.02em"
  title:
    fontFamily: "Figtree, system-ui, sans-serif"
    fontSize: "20px"
    fontWeight: 700
    lineHeight: 1
    letterSpacing: "-.01em"
  body:
    fontFamily: "Figtree, system-ui, sans-serif"
    fontSize: "13px"
    fontWeight: 400
    lineHeight: 1.35
  label:
    fontFamily: "Figtree, system-ui, sans-serif"
    fontSize: "10px"
    fontWeight: 600
    lineHeight: 1
  measurement:
    fontFamily: "JetBrains Mono, ui-monospace, monospace"
    fontSize: "13px"
    fontWeight: 500
    lineHeight: 1
rounded:
  card: "6px"
  control: "4px"
  tag: "3px"
spacing:
  compact: "6px"
  standard: "12px"
  inset: "16px"
  rail: "22px"
  gutter: "24px"
components:
  button-primary:
    backgroundColor: "{colors.coral}"
    textColor: "{colors.on-coral}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "28px"
  button-secondary:
    backgroundColor: "{colors.bg-4}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "0 12px"
    height: "28px"
  button-primary-hover:
    backgroundColor: "color-mix(in srgb, #e8616f 85%, #fff)"
    textColor: "{colors.on-coral}"
    rounded: "{rounded.control}"
  field-input:
    backgroundColor: "{colors.bg-1}"
    textColor: "{colors.text}"
    rounded: "{rounded.control}"
    padding: "0 9px"
    height: "28px"
  chart-selected:
    backgroundColor: "{colors.coral}"
    textColor: "{colors.on-coral}"
    rounded: "{rounded.control}"
    padding: "0 10px"
    height: "32px"
  song-card:
    backgroundColor: "{colors.bg-3}"
    textColor: "{colors.text}"
    rounded: "{rounded.card}"
---

# Design System: Charter

## Overview

**Creative North Star: "The Colour-Keyed Charting Instrument"**

The lanes are where the author works; the graphite surroundings behave like a well-labelled sampler faceplate in a rhythm-game client. This is dense professional creative software, not the old cold lab plate or grey DAW wall. A coral editing identity, aqua selection, and discrete function-colour legends make the state of the instrument readable without painting the whole workspace in accent colours. Home uses the same material and type system in a nav-and-song-card layout; its miniature charts use the game's note colours.

The built reference is `design/index.html`, `design/home.html`, their styles and scripts. The actual application is Rust/egui; `crates/charter-style/src/lib.rs` now carries these tokens and the shared components (LCD fields, toggle wells, cards, list rows, navigation items, the wordmark), and this reference wins where the two disagree. Port with `Color32`, 1–2px painter strokes, `CornerRadius`, circles and bundled OFL Figtree and JetBrains Mono TTFs; do not depend on browser compositing or icon fonts at runtime.

**Key Characteristics:**
- Six neutral graphite surface steps establish depth; colourful surfaces are reserved for specific actions and game-owned notes.
- Coral identifies editing and the cursor; aqua identifies selection, active layer and keyboard focus.
- Rounded cards and compact rectangular controls coexist with a time-aligned ruler, audio and lane grid.
- Numbers use mono; names and labels use mixed-case Figtree.

## Colors

The surface is neutral graphite. Function keys are small, legible labels and indicators rather than a rainbow background.

### Primary
- **Editing coral** (`coral`): play action, cursor line/band and position plate, editing chart fill, lane-key tints, top rule, title marker, active workspace underline and Accept fit. Coral itself is for lines, marks and tints; wherever text or an icon sits on a coral surface (play, Accept fit, the selected chart, the cursor plate, switches), the surface is the deeper `coral-fill` (#cc4555) with white `on-coral` text, 4.6:1. Hover lifts a fill to `coral`.

### Secondary
- **Selection aqua** (`aqua`): selected notes and marquee, active layer frame and subtle wash, input border and keyboard focus outline.
- **Playback green** (`green`): running playback, section marks, engaged listening indicators and Speed legend.
- **Timing yellow** (`yellow`): timing anchors and previews, BPM/Signature legends and pending fit.
- **Bookmark lilac** (`lilac`): bookmark marks and Lane width legend.

### Tertiary
- **Snap orange** (`orange`): Snap legend, unavailable-drive notice, locked and unsaved indicators.
- **Recording red** (`red`): Record control and refusal feedback, distinct from editing coral.

### Neutral
- **Sunk graphite** (`bg-0`): lane interior, waveform ground and thumbnail chart.
- **Chrome graphite** (`bg-1`): menu, transport, panel backing, status and home navigation.
- **Stage graphite** (`bg-2`): notefield surround and home main.
- **Card graphite** (`bg-3`): song sections, recent-song cards, cursor facts, LCD wells.
- **Control graphite** (`bg-4`): resting tools, badges and control fills.
- **Hover graphite** (`bg-5`): hovered/engaged tools.
- **Dividers** (`line`, `line-2`): 1px region edges and stronger grid/column separation.
- **Text** (`text`, `text-2`): primary and secondary words; `text-3` is for ticks and decoration only, never words. Zoom's function legend uses `text` white.
- **Ruleset notes** (`note-tap`, `note-hold`, `note-mine`, `note-selected`): default blue taps, deeper blue holds, red mine strokes and pale selected taps. A plugin owns the actual note colours and shapes.

### Named Rules
**The Editing Versus Selection Rule.** Coral marks the chart being edited and its cursor; aqua marks the selected object, focused input or active layer. Never use layer colour as a replacement for game-owned note colour: the layer is only a 3px edge stripe.

**The Keyed Legend Rule.** BPM/Signature are yellow, Snap orange, Speed green, Zoom white and Lane width lilac. Their small LCD labels carry those colours while the readings remain clear text on graphite.

## Typography

**Display Font:** JetBrains Mono (bundled TTF for egui; ui-monospace fallback in the canvas).
**Body Font:** Figtree (bundled TTF for egui; system-ui fallback in the canvas).
**Label/Mono Font:** Figtree for control labels; JetBrains Mono for every number.

**Character:** Mixed-case Figtree gives the dense chrome an approachable creative-software register. Monospaced, tabular numerals keep changing transport, ruler, timestamps, counts and percentages stable. The canvas bundles Figtree 400/500/600/700 and JetBrains Mono 400/500.

### Hierarchy
- **Display** (500, 24px): transport position, stacked over its 11px time at every width so the controls follow it closely; its separators are coral, and each part keeps the width of its widest usual reading so nothing beside it jumps. The mock still shows an earlier 30px position beside its time. The cursor plate uses 18px bold mono.
- **Headline** (700, 32px): home page title.
- **Title** (700, 20px): edited chart heading; card song names use 14px semibold.
- **Body** (400, 13px, 1.35): panels, controls and metadata.
- **Label** (600, 10px): LCD legend above the 13px mono value; column heads and section titles use 12–13px Figtree.
- **Measurement** (500, 13px): BPM, snap, speed, zoom and width; clocks, ruler and counts use smaller mono sizes.

### Named Rules
**The Number Has Its Own Voice Rule.** Numbers, including dates, counts, keyboard labels and the large transport position, use JetBrains Mono; UI words use Figtree. Do not revive the condensed uppercase display of the previous world.

## Layout

The editor stacks a 32px menu, 60px transport, flexible body and 28px status. Its 300px song panel (260px at 1500px and below) opens by default and collapses using the transport button, its own control or `\`, preserving the choice. Freed width goes to the lanes. The 52px field header leads to a shared column-head row: the cursor plate and minimap measure from the actual row height, not a guessed offset. On the left the wordmark, transport, panel and status align to a 22px rail; menu, settings, chart header and status end 16px from the right.

The ruler is 64px; audio uses `clamp(110px, 8vw, 200px)`. Automatic lane width takes the viewport remaining after panel, ruler, audio, flexible gutters, 240px cursor plate and 56px minimap, divided by lane count and clamped 92–144px. The author can override all lane widths together via transport +/- or a lane-head right-edge drag (40–320px, remembered); double-click either control to restore auto. Beat spacing scales with notefield height. There is **no timing column**: timing anchors, section and bookmark marks start at the ruler tick rail and span ruler and audio (all stems when split), leaving bar numbers clear.

At 1360px and below, Signature folds into BPM and the cursor plate yields to lanes; at 1180px and below, secondary transport controls and verbose fit copy leave, listening keeps its icon/LED, and audio becomes 84px. Canvas minimum is 900px. Home has a 220px nav, main song-card grid and 60px bottom action bar; at 1180px its nav becomes a 64px icon rail, main inset reduces and list metadata compresses. Song cards switch to list rows and remain listed when their drive is offline.

**Stems and Compare are draft canvas views, not shipped Rust features.** Stems separates Drums, Bass, Vocals and Other: the remembered focused stem keeps the audio width and has a speaker mute; others become 30px strips, focusable by click. A yellow progress indicator under Audio announces separation. Compare inserts reference lanes between audio and edited lanes under dim “Extreme · reference” and coral “Hard · editing” group heads, with E/H counts under each bar number matching their groups. Reference notes are outlined; already-copied notes acquire a faint fill and a short outward stub. Click/Shift+click select reference notes; Ctrl+C copies and Ctrl+V pastes at the cursor to the active layer of the edited chart, flashing the result. Reference is never edited. Both views work together (`#stems,compare`). When tight, the cursor plate goes, reference lanes narrow to 36px, Compare folds the panel temporarily (restoring it afterward), then edited lanes narrow to 56px. Fit copy condenses to “Fit pending” while its actions remain; detail is available on hover/focus.

**The Lanes Lead Rule.** Note placement is the focus. The panel collapses and lanes absorb its width; surrender contextual readouts, secondary chrome and audio width before squeezing playable columns.

## Elevation & Depth

Depth is primarily six flat graphite steps, not ambient floating shadows. 1px dividers and the occasional stronger rule register panels and the time grid. Inset strokes identify selected layers and the 3px layer edge on notes; a tight ring separates the cursor dot from its ground. These are painter strokes, not hard offset drop shadows. Home thumbnails clip their miniature charts to card corners. CSS `color-mix` tints are fixed translucent `Color32` overlays or premixed colours in egui, not runtime CSS dependencies.

## Shapes

Cards and viewport top corners use the soft 6px card radius; controls and fields use 4px, compact tags 3px. State LEDs, section/bookmark dots, layer swatches and the cursor handle are circles. Notes use small 2–3px corners, while mines remain crossed plugin-owned strokes. Focus is a 2px aqua outline offset from the target; pending is a ring/dashed preview, active a filled dot or fill. Preserve form and wording alongside hue. In egui, use `CornerRadius` and painter strokes; draw CSS `clip-path` silhouettes and the vertical stem labels with painter paths/rotated text or an equivalent horizontal label where rotated text is unsupported—never require browser `writing-mode`.

## Components

### Buttons
- **Primary:** 28px high coral action with dark foreground and 4px corners (Accept fit, home New song); brighter coral hover. The transport play control is 52×40px, switches to green during playback, and lives among 40px-high transport tools. Record is a separate true red.
- **Secondary and tools:** 28px neutral action, 32px general tool, 24px small tool; transport overrides full-size tools to 40×40px. Hover advances from `bg-4` to `bg-5`; 2px aqua keyboard focus is visible. Listening controls share a segmented well and pair their on fill with a small green LED.
- **Keyboard ownership:** focused controls keep Space/Enter and inputs keep typing; chart keys work only while page/notefield owns focus. Mouse clicks do not transfer focus to buttons.

### Chips
- **Compact tags:** 3px corners, 11px labels on graphite; section counts use mono. Home chart chips sit in short rows; no pill treatment.

### Cards / Containers
- **Song sections and recent songs:** 6px corners and `bg-3`, separated by gutters rather than ambient shadows. Recent-song cards show a game-colour miniature chart, cover placeholder, song metadata, chart chips and location; offline cards dim the thumbnail and clearly explain why they cannot open. Home start actions use the same card vocabulary.
- **Selected chart:** coral-filled 32px row with dark text, unlike the aqua-framed active layer; these states cannot be conflated.

### Inputs / Fields
- **Panel field:** 28px, `bg-1` fill, 4px corners, 9px horizontal inset and transparent resting border. Hover reveals `line-2`; focus changes the border to aqua. Search uses a 34px bordered field and aqua `:focus-within`.
- **Transport LCD:** uniform 40px field with a shared 11px label row above a 20px numeric-value row, in `bg-3` with 4px corners; the function-coloured legend stays separate from its white mono reading.

### Navigation
- **Editor:** plain menu text on chrome with graphite hover; collapsible card sections use chevrons and count tags. Home: coral underline on active workspace/tab, active Songs row with inset coral edge and icon; at narrow widths only nav icons remain. Keep labels/accessible names when the visible text folds.

### Notefield and annotations
The coral top rule and lane-head keys mark the edited group; the coral cursor is a 2px line with a low-alpha band and round ruler handle. Aqua outlines selected notes and a dashed translucent marquee. Timing is yellow (solid anchors, dashed pending), sections green, bookmarks dashed lilac. Layer identity is a 3px edge, never a note-kind fill. Ghost notes are outlined; refusal uses a red outline flash and no geometry shift. Reduced-motion mode removes flashes and chevron transitions.

## Do's and Don'ts

### Do:
- **Do** align ruler, waveform/stems and lanes to one time axis and keep panel/readout edges shared.
- **Do** pair state colours with a dot/ring, fill/outline, text or explicit accessibility state.
- **Do** port CSS tints to premixed/translucent `Color32`, dashed lines to painter segments, and fonts to bundled OFL TTFs; use egui's existing `egui_phosphor` icon mapping.
- **Do** keep home and editor on the same graphite, coral, aqua, rounded-control and numeric-type system.

### Don't:
- **Don't** recolour plugin-owned notes with layer colours or equate coral editing with aqua selection.
- **Don't** return to charcoal/bone spectral hairline-only styling, Barlow/Azeret type or sharp-corner line-only state.
- **Don't** treat synthetic demo songs, fit results, waveform or chart data as product data.
- **Don't** require CSS `color-mix`, `writing-mode`, `clip-path`, icon fonts or browser-only effects in the egui implementation.

**Not canonized:** The canvas's “Synthetic demo data” disclosure and mock song contents are reference-only; browser-delivered Phosphor glyphs and CSS-specific tint/vertical-text techniques are implementation details, not portable tokens. The stray `!important` radius override on the cursor plate is a CSS correction, not a new radius.
