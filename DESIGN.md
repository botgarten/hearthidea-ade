---
name: HearthIDEA ADE
description: The app icon at room scale. A glowing core between two pillars, with agents on a dotted orbit, set in midnight indigo.
colors:
  ink-0: "#090a17"
  ink-1: "#11122a"
  ink-2: "#1d1f3f"
  ink-3: "#2a2d57"
  pillar-hi: "#f4f2ff"
  pillar-lo: "#a9a6d9"
  pillar-ink: "#15163a"
  text-2: "#c3c0ea"
  text-3: "#9793c9"
  orbit: "#8f88ff"
  core-hi: "#ffc46b"
  core: "#ff6a3d"
  core-lo: "#e0356f"
  cream: "#fff4e0"
  violet: "#9a8cff"
  teal: "#5ad1c4"
  amber: "#ffb35c"
  rose: "#ff8fb0"
typography:
  display:
    fontFamily: "Bricolage Grotesque, Avenir Next, sans-serif"
    fontSize: "clamp(2.5rem, 4.6vw, 4.4rem)"
    fontWeight: 800
    lineHeight: 0.97
    letterSpacing: "-0.035em"
  headline:
    fontFamily: "Bricolage Grotesque, Avenir Next, sans-serif"
    fontSize: "clamp(2.1rem, 4.2vw, 3.7rem)"
    fontWeight: 800
    lineHeight: 1
    letterSpacing: "-0.03em"
  title:
    fontFamily: "Bricolage Grotesque, Avenir Next, sans-serif"
    fontSize: "clamp(1.45rem, 2.2vw, 1.9rem)"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.02em"
  title-sm:
    fontFamily: "Bricolage Grotesque, Avenir Next, sans-serif"
    fontSize: "1.18rem"
    fontWeight: 700
    lineHeight: 1.25
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Hanken Grotesk, Avenir Next, sans-serif"
    fontSize: "1.0625rem"
    fontWeight: 400
    lineHeight: 1.6
  lede:
    fontFamily: "Hanken Grotesk, Avenir Next, sans-serif"
    fontSize: "clamp(1.05rem, 1.35vw, 1.2rem)"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "Azeret Mono, ui-monospace, SF Mono, monospace"
    fontSize: "0.78rem"
    fontWeight: 500
    lineHeight: 1
    fontFeature: "\"liga\" 0, \"tnum\" 1"
rounded:
  kbd: "5px"
  button: "13px"
  frame: "16px"
  field: "18px"
  row: "22px"
  panel: "40px"
  pillar: "64px"
  pill: "999px"
spacing:
  gutter: "clamp(1.1rem, 4vw, 3.5rem)"
  container: "1240px"
  section: "clamp(4.5rem, 9vw, 8rem)"
  spread-gap: "clamp(1.6rem, 4vw, 3.5rem)"
  chip-gap: "0.5rem"
components:
  button-primary:
    backgroundColor: "{colors.core}"
    textColor: "#2a0b10"
    typography: "{typography.body}"
    rounded: "{rounded.button}"
    padding: "0 1.15rem"
  button-primary-done:
    backgroundColor: "{colors.teal}"
    textColor: "#06231f"
    rounded: "{rounded.button}"
  install-field:
    backgroundColor: "{colors.ink-0}"
    textColor: "{colors.pillar-hi}"
    typography: "{typography.label}"
    rounded: "{rounded.field}"
    padding: "1rem 1.15rem"
  chip-fact:
    backgroundColor: "{colors.ink-2}"
    textColor: "{colors.text-3}"
    rounded: "{rounded.pill}"
    padding: "0.5rem 0.8rem"
  chip-goal-on:
    textColor: "{colors.core-hi}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "0.5rem 0.8rem"
  nav-link:
    textColor: "{colors.text-2}"
    typography: "{typography.body}"
  nav-lang:
    textColor: "{colors.text-2}"
    rounded: "{rounded.pill}"
    padding: "0.35rem 0.7rem"
  pillar-card:
    backgroundColor: "{colors.pillar-hi}"
    textColor: "{colors.pillar-ink}"
    rounded: "{rounded.pillar}"
    padding: "clamp(2.2rem, 4vw, 3.4rem) clamp(1.6rem, 3vw, 2.6rem)"
  ring-panel:
    backgroundColor: "{colors.ink-1}"
    textColor: "{colors.text-2}"
    rounded: "{rounded.panel}"
    padding: "clamp(1.6rem, 3vw, 2.4rem)"
  shot-frame:
    backgroundColor: "#1e1f22"
    rounded: "{rounded.frame}"
  orbit-target:
    backgroundColor: "{colors.ink-1}"
    textColor: "{colors.text-2}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "0.38rem 0.72rem 0.38rem 0.55rem"
---

# Design System: HearthIDEA ADE

## Overview

**Creative North Star: "The Hearth in Orbit"**

The system is the app icon at room scale. A glowing ember core sits between two lavender-white pillars, agents circle it on a dotted ring, and the dark is a deep midnight indigo that runs from a lifted tile tone at the top of the page to near-black at the edges. Each device on the page comes from that icon: pill-shaped pillars become cards, the core becomes the primary action and the highlighted phrase, and the dotted orbit becomes the system's line language. The ring is also the sandbox, so "inside" and "outside" are spatial ideas the page draws rather than only labels.

Density is moderate and editorial. Large heavy display type sits above calm body copy on generous section spacing. Proof comes from real screenshots in quiet frames, and the one live device is the orbit canvas in the hero. The ember is rare. Most of the surface is indigo and lavender, and the warm gradient marks the one thing in view that is lit: the core, the copy action, or the active state. Fire stays quiet. The core glows but nothing burns.

**Key Characteristics:**
- Midnight indigo ground with tonal lifts, built from layered radial and linear gradients rather than flat fills.
- Lavender pillar white for type and structure, with a three-step text ramp (pillar-hi, text-2, text-3).
- A single ember gradient (core-hi to core to core-lo) kept for what is lit or active.
- Agent dots (violet, teal, amber, rose) used only as data colours that identify an agent or a state.
- Dotted orbit strokes with round dots and wide gaps as dividers and connectors.
- Generous radii, from fully rounded pills down to soft 16px frames, and no sharp corners on containers.

## Colors

A dark indigo night lit by one warm ember, with lavender for structure and a small set of agent colours that carry meaning.

### Primary
- **Ember Core** (core, with core-hi and core-lo): the brand's heat. As a 135deg gradient (core-hi, core at 45%, core-lo) it fills the copy button, the crossbar diamond and the final journey node. Text selection uses core, and the caret is core.
- **Ember Glow** (core-hi): the lit phrase in every headline (the `lit` span), the shell prompt `$`, the version pill, the focus ring and link hover. It is the readable, text-safe step of the ember.
- **Hearth Cream** (cream): the heart of the core. It appears only inside the core diamond and as the bright head of a probe on the orbit canvas.

### Secondary
- **Pillar White** (pillar-hi to pillar-lo): primary text and headings on indigo. As a 180deg gradient it fills the two pillar cards, which take dark **Pillar Ink** (pillar-ink) text.
- **Orbit Lavender** (orbit): the dotted ring, dotted rules and underline tint (at 0.5 to 0.7 alpha). Dashed borders on the inside-ring panel and the "coming next" status markers use it too.

### Tertiary (data colours)
- **Agent Violet** (violet): Claude's dot and the default list-bullet dot. Spec file names and journey node rings also use it.
- **Agent Teal** (teal): Codex's dot, and the "allowed / works / done" state. This covers the inside-ring marker, the copy-done state and the approval gate.
- **Agent Amber** (amber): Copilot's dot and the third bullet set.
- **Agent Rose** (rose): Gemini's dot on the canvas and in the roster.

### Neutral
- **Night** (ink-0): page edges, the install field ground at 0.72 alpha, and the outside-ring panel.
- **Tile** (ink-1): the icon tile. It is the default ground tone, the orbit target ground and the theme colour.
- **Lifted Tile** (ink-2): the top of the page gradient, chip and row grounds at 0.45 to 0.5 alpha, and the kbd ground.
- **Hairline** (ink-3): all 1px borders, list dividers and the scrollbar thumb.
- **Moon Text** (text-2): secondary text, ledes and nav links.
- **Dusk Text** (text-3): tertiary text, captions, hints and the "when" side of hooks.

### Named Rules
**The One Ember Rule.** The ember gradient and core-hi mark what is lit or actionable. That means the core, the primary action, the current state, and one highlighted phrase per heading. Never use them for decoration, section backgrounds or secondary buttons.

**The Data-Colour Rule.** Violet, teal, amber and rose identify an agent or a state. They do not decorate, and they never fill large surfaces. Teal always means allowed or done.

## Typography

**Display Font:** Bricolage Grotesque (with Avenir Next, sans-serif), self-hosted, weights 400 to 800.
**Body Font:** Hanken Grotesk (with Avenir Next, sans-serif), self-hosted, weights 400 to 600.
**Label/Mono Font:** Azeret Mono (with ui-monospace, SF Mono), self-hosted, ligatures off and tabular numerals on.

**Character:** A heavy, tightly tracked grotesque with a bit of warmth in its quirks carries the headlines. A plain, even body face keeps reading calm. The mono face holds everything a developer would type or read in a terminal: commands, paths, hosts, versions and file names.

### Hierarchy
- **Display** (800, clamp(2.5rem, 4.6vw, 4.4rem), 0.97, -0.035em): the hero h1 only, balanced wrap, with its second sentence in core-hi.
- **Headline** (800, clamp(2.1rem, 4.2vw, 3.7rem), 1, -0.03em): section h2, at most 20ch, with the closing phrase lit in core-hi.
- **Title** (700, clamp(1.45rem, 2.2vw, 1.9rem), 1.25, -0.02em): feature spread headings, subheads and pillar headings (pillars run to 1.95rem).
- **Title small** (700, 1.18rem, 1.25, -0.01em): default h3, journey step titles, roster names (1.14rem) and bolded point leads (1.04rem). All are set in the display face.
- **Body** (400, 1.0625rem, 1.6; 1rem under 560px): running copy. Section ledes run 1.12rem at 60ch, and the hero lede is fluid at 38ch.
- **Label** (Azeret Mono 500, 0.66 to 0.82rem, line-height 1): commands, paths, chips, orbit targets and spec file names. It stays sentence case with no uppercase tracking.

### Named Rules
**The Lit Phrase Rule.** A headline may light exactly one closing phrase in core-hi. No other colour is used inside headings.

**The Terminal Truth Rule.** Anything a user would type or see in a shell is set in Azeret Mono. Prose is never set in mono.

## Layout

The page uses a single centred column of at most 1240px with a fluid side gutter (clamp(1.1rem, 4vw, 3.5rem)). Sections are separated by large top padding (clamp(4.5rem, 9vw, 8rem)) and not by boxes or background bands. The hero is an 11:13 two-column grid at min(90vh, 880px) tall: the pitch is on the left, and on the right the live orbit bleeds 2rem past the column edge. Feature spreads are 8:5 screenshot-to-text grids that swap sides on alternate rows. The pillar section is a three-column "H" (pillar | crossbar | pillar), and the crossbar overlaps both pillars by 2.2rem. Lists are hairline-ruled rows (roster, points, ring lists) instead of cards.

Breakpoints: at 1080px the hero, spreads and status stack, and the nav keeps only GitHub and the language switch. At 860px the H, ring split, roster and hook rows go to one column, and the journey goes to two columns and drops its dotted connector. At 560px everything is single column, the install field stacks its button below the command, and the version pill hides.

## Elevation & Depth

Depth comes from light, not material. The page ground is a layered gradient: a warm ember radial bloom behind the hero, a faint violet bloom lower down, and a long indigo linear wash from lifted tile to night. Surfaces sit on it as translucent indigo tints with hairline borders. Shadows are long, soft and dark, falling well below the element with negative spread, and often have a faint inner top highlight. The ember is the only thing that emits light: the core diamond has a wide coloured glow, and the canvas core is shadow-blurred in ember.

### Shadow Vocabulary
- **Field drop** (`box-shadow: 0 18px 40px -18px rgba(0,0,0,.85), inset 0 1px 0 rgba(244,242,255,.06)`): the install field.
- **Button lift** (`box-shadow: 0 8px 18px -10px rgba(0,0,0,.9), inset 0 1px 0 rgba(255,244,224,.55)`): the ember copy button. It deepens on hover.
- **Pillar drop** (`box-shadow: 0 30px 60px -30px rgba(0,0,0,.9), inset 0 2px 0 rgba(255,255,255,.6)`): pillar cards.
- **Frame drop** (`box-shadow: 0 40px 80px -40px rgba(0,0,0,.95), 0 0 0 6px rgba(29,31,63,.6)`): screenshot frames, with a 6px lifted-tile halo.
- **Core glow** (`box-shadow: 0 0 60px 10px rgba(255,106,61,.45), 0 0 120px 30px rgba(224,53,111,.25)`): the crossbar diamond only.
- **Dot halo** (`box-shadow: 0 0 0 4px color-mix(in srgb, <dot> 20%, transparent)`): agent and bullet dots.

### Named Rules
**The Only Fire Glows Rule.** Coloured glow belongs to the ember core alone. Every other shadow is a dark, diffuse drop.

## Shapes

The form language is the icon's rounded pillar. Every container is rounded, and the radius grows with the container's size: 5px kbd, 13px buttons, 16px screenshot frames, 18px install field, 22px hook rows, 40px ring panels, and 64px pillars (44px when stacked). Chips, nav language switch, version badge and orbit targets are full pills. Dots are circles. The core is a rounded square turned 45deg, with a smaller cream rounded square inside it.

Lines come in three kinds. Hairline solid borders (ink-3) structure things. Dotted orbit rules (round dots at 1.6px radius, 16 to 18px pitch) separate sections and connect steps. Dashed borders mean "inside the ring" (dashed orbit border on the inside panel) or "not yet" (dashed status markers). State is drawn as a mark, not only a hue: allowed is a solid teal dot with a halo, and blocked is a ring crossed by a 45deg bar.

## Components

### Buttons
- **Character:** A single warm, tactile primary action. There are no secondary button styles. Text links do that job.
- **Shape:** gently rounded (13px), set 0.4rem inside its parent field.
- **Primary:** ember gradient fill with dark wine text (#2a0b10), Hanken Grotesk 700 at 0.92rem, an inline 1.05em stroke SVG icon and a label.
- **Hover / Focus:** lifts 1px, brightness 1.06 and a deeper drop, using the house ease (cubic-bezier(.16,1,.3,1)) over .25s. Active returns to rest. Focus is the global 2px core-hi outline at 3px offset.
- **Done state:** a mint-to-teal gradient with deep teal text (#06231f). A polite live region announces the copy.

### Install Field
- **Style:** a night-tinted field (ink-0 at 0.72 alpha) with a hairline border and 18px radius. It holds the command in mono at 0.82rem with a core-hi `$` prompt that cannot be selected. The command wraps at break opportunities and never scrolls sideways. The ember button sits inside the field's right edge, and under 560px it stacks below the command.

### Chips
- **Fact chips:** full pills with a hairline border on lifted tile at 0.45 alpha. Labels are in text-3 body, and values are bold mono in pillar-hi.
- **Goal chips:** mono pills with a hairline border. The selected ones take an ember-tinted border, core-hi text and a 10% core ground.

### Cards / Containers
- **Pillar card:** a pillar-white gradient with pillar-ink text, 64px radius and the pillar drop. Inside it, rows are split by dashed dark hairlines and use a two-column label/description grid.
- **Ring panel:** 40px radius. The inside variant has a dashed orbit border on tile at 0.55 alpha. The outside variant has a solid hairline border on night at 0.6 alpha.
- **Hook row:** 22px radius on lifted tile at 0.5 alpha with a hairline border. It is a when/then grid.
- **Screenshot frame:** 16px radius, clipped, with an IDE-grey ground (#1e1f22) behind the image, a hairline border and the frame drop. The caption sits below in text-3.

### Navigation
- **Style:** a wordmark (38px icon, Bricolage 700) with a mono version pill in core-hi. Section links are in text-2 body at 0.93rem with no underline, and turn pillar-hi on hover. The language switch is a hairline pill. Below 1080px only GitHub and the language switch remain.
- **Links in prose:** pillar-hi text with a 1px orbit-lavender underline at 0.22em offset. On hover both text and underline turn core-hi.

### Orbit (signature)
The live hero canvas draws the brand mark in motion. Twin pillar-gradient bars flank an ember diamond that breathes (±3.5%) around a cream heart, with a soft ember-to-violet radial glow. Agents ride a dotted ring as coloured dots with mono name labels. Targets are mono pills placed in HTML over the canvas: inside targets carry a teal dot, and outside targets carry a crossed ring. Clicking or focusing a target sends a probe. Probes to inside targets land and turn the pill teal ("allowed"). Probes to outside targets stop at the ring with an ember burst and turn the pill ember-tinted ("blocked"). Reduced motion freezes the orbit and resolves the state at once.

### Dotted Journey
Four steps are strung on a horizontal dotted orbit line. Each node is a tile-filled circle ringed in violet, and the final node is filled with ember. Each step shows a mono file name in violet, a title, a short description and a teal "you approve" gate.

### Roster and Points
Rows are ruled by hairlines and led by a coloured dot with a 4px tinted halo. The dot colour is the agent's data colour (roster) or the list's set colour (points: violet, teal, amber).

## Do's and Don'ts

### Do:
- **Do** keep the ground indigo and layered: a tile-to-night linear wash with at most one ember bloom and one violet bloom behind content.
- **Do** keep the ember gradient and core-hi for the one lit thing in view: the core, the primary action, the current state or the lit headline phrase.
- **Do** draw state as a mark plus colour: a solid teal dot for allowed, a crossed ring for blocked, a dashed ring for not yet.
- **Do** use dotted orbit rules (round dots, 16 to 18px pitch, orbit lavender at about 0.5 alpha) to separate sections and connect sequences.
- **Do** set commands, paths, hosts, versions and file names in Azeret Mono with ligatures off.
- **Do** frame real product screenshots in the 16px frame with its 6px lifted-tile halo, and caption them in text-3.
- **Do** let radius grow with container size, with full pills for chips and targets.
- **Do** honour reduced motion: freeze the orbit, drop smooth scroll and keep transitions near zero.

### Don't:
- **Don't** spread the ember onto section backgrounds, borders of ordinary cards, secondary buttons or decorative icons.
- **Don't** use agent data colours (violet, teal, amber, rose) as decoration or as large fills. Teal must keep meaning allowed or done.
- **Don't** put coloured glows on anything but the ember core. Other shadows are dark, long and diffuse.
- **Don't** use square-cornered containers or solid black (#000) grounds.
- **Don't** add uppercase tracked labels or kicker lines above headings. Headings open their sections directly.
