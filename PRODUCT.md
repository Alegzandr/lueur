# Product

<!-- impeccable:product-schema 1 -->

## Platform

desktop

Desktop app written in Rust, its window drawn with GPUI (Zed's interface
framework), on Windows, macOS and Linux. The window is resizable with a 960 × 640 minimum; it is not a website and has no
mobile layout.

## Users

People who want one app to drive the smart bulbs in their home, whatever
the brands they bought: per-light power, brightness, white and colour, moods,
effects and a sleep timer, set from the window or the tray. Among them, PC
players who game at night in a dim room, people watching films and people
listening to music (the Music effect) also let the lights follow the screen
or the sound.

Most are not lighting specialists. They own one or several brands of bulb,
know their phone app, and expect setup to take minutes.

## Product Purpose

Lueur makes the smart bulbs already in a home easy to drive, from one app,
whatever their brand, and takes care of the details the bulbs' own apps
leave out. Each light has its power, brightness, white and colour; moods
(Natural light, Daylight, Reading, Relax, Night light) and effects (Music,
Rainbow, Sunset, Ocean, Candle) go to the whole room or to chosen lights; a
sleep timer fades everything off. Motorised curtains and shutters, which set
how much daylight comes in, open and close beside the lights. With Screen, the light around you follows
what's on screen: you sketch your room, place the screen, the seat and each
light where it really stands, and each light mirrors the part of the
picture that matches its place.

Success: the bulbs are found in a few minutes, every light does what was
asked at the first try, the small cases (walls, quitting, several
computers, a mistake) are already handled, and the user forgets the app is
running.

## Positioning

Several things together, the first one leading:

- **Care in every detail.** Light corrected for the wall colour, effects
  that keep playing on the bulb after quitting, computers that share bulbs
  instead of fighting over them, undo for every removal, a bulb called by
  its name, flashes kept under three a second.
- **The room plan.** Each light mirrors the slice of the picture that matches
  where it really stands (sideways position, height, distance), not a generic
  left/right zone.
- **Latency.** With Screen and Music, colours reach the bulbs many times a
  second (Yeelight music mode, Hue Entertainment streaming), with no visible
  delay.
- **Local, free, many brands.** One open-source (MIT) app for Yeelight, Smart
  Life / Tuya, Philips Hue, WiZ, LIFX, Govee and Nanoleaf, driven over the
  local network with no cloud once a bulb is set up.
- **Safe next to anti-cheat.** Desktop capture only, the way OBS and Discord
  do it; no hooks, no injection, no overlay, no simulated input.

## Operating Context

- Used at night in a dim room, often while a fullscreen game or film runs;
  the window is opened briefly between sessions, the tray menu during them.
- Six pages: **Lighting** (Screen, effects, moods, a white or a colour
  of one's own, per-light controls, sleep timer), **Curtains** (open, stop,
  close and set the curtains and shutters, favourite positions), **Room** (top-down floor
  plan to draw on, and the list of what the room holds, curtains included,
  to name and remove), **Devices** (bulbs and curtains: discovery, identify,
  pairing, Smart Life import), **Share** (send one's bulbs and curtains to another computer
  running Lueur, the configuration file), **Settings**.
- On Windows, Screen starts by itself when a game or video goes
  fullscreen and restores each light afterwards.
- Several computers in the house can run Lueur; whoever changes a light
  last has it. A light set by hand on one shows the same on the others; a
  bulb one plays an effect on shows that computer's name on the others,
  with *Take over*.
- Keyboard: Ctrl/⌘ + 1–6 switches page, Ctrl/⌘ + Enter starts or stops;
  on the plan, arrows nudge, Delete removes, Esc deselects, Shift snaps.
- Updates install themselves at launch, signed and forward-only.

## Capabilities and Constraints

- Tray app, installs without admin rights on Windows. Linux has no tray
  yet: there, closing the window quits.
- No web view and nothing fetched to draw the window: the font, the icons
  and the photographs are built into the executable.
- One dark appearance, made for the dim room Lueur is used in.
- Undo for removing a light and undo/redo on the room plan; a change to the
  room while effects play restarts them on it once it rests, with nothing to
  confirm.
- Sharing and configuration export carry the keys, so nothing is paired
  twice: sealed for the receiving computer in Share, in the clear in the
  file, which the window says.
- Hue, WiZ, LIFX, Govee and Nanoleaf are supported but not yet tested on
  hardware; only Yeelight Color and Smart Life / Tuya (v3.3) are tested.
- Roadmap, not shipped: WLED, per-light manual zone override, multi-monitor
  spanning, per-zone brightness curves.

## Brand Commitments

- Name: **Lueur**. Logo: `assets/logo.svg` (the mark the window shows:
  `crates/lueur-gpui/assets/logo-mark.svg`).
- Interface in English and French (`locales/en.json`, `locales/fr.json`);
  brand names stay the same in every language.
- Voice: plain, concrete sentences that say what happens ("the light around
  you follows what's on screen"); no jargon, no superlatives, no hype. A bulb
  is called by its name or brand where its light is shown, never by its
  address.
- Tagline: "One app for all your smart bulbs, whatever the brand, with care
  in every detail."
- The mode that follows the screen is called **Screen** (**Écran**), never
  "ambilight", a term that is both a Philips trademark and too narrow for
  what Lueur is.

## Evidence on Hand

- Screenshots of every page: `docs/screenshots/`.
- The README's full feature, privacy and anti-cheat explanations.
- No testimonials, user counts, press, benchmarks or latency figures exist;
  do not invent any.

## Product Principles

- **Set up once, then disappear.** The window is for setup and choices; play
  happens in the game, with the tray and automatic start doing the rest.
- **The room is the model.** Every light decision follows from where things
  really stand; the plan is the source of truth, not abstract zones.
- **Say what happens, plainly.** Copy explains the effect on the lights, in
  either language, without technical vocabulary.
- **Local and honest.** Nothing leaves the network without reason, and the
  app states its limits (untested families, unencrypted credentials without
  a keyring) instead of hiding them.
- **Never get in the way of the game.** No overlay, no input, no capture
  tricks, no visible lag.

## Accessibility & Inclusion

- Photosensitivity guard on every mode's output (`crates/lueur-core/src/safety.rs`),
  always on with no setting to turn it off: no light, and not the room,
  flashes more than three times a second. The music's white flashes can be
  turned off.
- The animated backdrop, the animated tiles and the spinners have a still
  form, used under reduced motion. On Windows it follows "Show animations in
  Windows"; macOS and Linux are not read yet.
- Full keyboard use, including on the room plan.
- Every control tells screen readers what it is, its name and its state,
  through GPUI's AccessKit integration.
- English and French with equal standing.
