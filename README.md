<div align="center">

<img src="assets/logo.svg" width="96" height="96" alt="">

# Lueur

**One app for all your smart bulbs, whatever the brand, with care in every detail.**

Switch them, dim them, pick their white or their colour, play a mood or an
effect, set a sleep timer, or let them follow what's on screen, and open or
close the curtains and shutters, from one window or the tray.

[**Download the latest version**](https://github.com/Alegzandr/lueur/releases/latest)

*Windows · macOS · Linux, free and open source*

<br>

<img src="docs/screenshots/room-dark.png" width="820" alt="Lueur's room plan: a screen, the seat facing it, two lights behind the screen and a floor lamp across the room, each glowing with the part of the picture it mirrors.">

</div>

---

## Why Lueur

Yeelight, Philips Hue, WiZ, LIFX, Govee, Nanoleaf and Smart Life / Tuya
bulbs sit side by side in one window, found on your network and driven over
it, with no cloud once a bulb is set up. Each light has its power,
brightness, white and colour, here or in the tray menu, and is called by
its name, never by its address. A light switched at the wall, from its
maker's app or by another computer shows as it is within half a minute
(all but Govee, which cannot say).

On the Lighting page every light has its own switch, and *All off* and the
*Sleep timer* sit right above them. What you choose next goes to the whole
room, or, once you click a light's card, to that light alone: a
mode, still (Natural light, which follows the time of day, Daylight,
Reading, Relax and Night light, then White and Colour, which hold a white
or a colour you pick, with only the settings that mode takes under them) or
animated (Screen, Music, which plays the
track on your lights like a stage, Rainbow, Sunset, Ocean and Candle), a
brightness, a white or a colour. Save the current lighting as a scene, say
Film with the TV light on Screen, the kitchen off and the desk on Night
light, and bring it back in one click; if you never use scenes, fold them
away. The sleep timer fades everything off
at night after 15, 30 or 60 minutes, or any number you type.

Daylight is part of a room's light too. Motorised curtains, blinds and
shutters, from Somfy TaHoma to Shelly, IKEA, PowerView and Motion Blinds,
have a page of their own: open them, stop them, close them or set how far,
one by one or all together, and a scene brings them back to where they stood
([which ones work](#curtains-blinds-and-shutters)).

The small things are taken care of. Lueur corrects every light for the
colour of your walls. Quit it, and on most bulbs a light playing Rainbow or
Candle goes on playing it by itself. Run it on several computers, and they
share the bulbs instead of fighting over them. Switch a bulb off at the
wall or from its maker's app, and Lueur shows it off too. Remove a light by mistake,
and one click brings it back. Whatever plays, no light flashes more than
three times a second.

With **Screen**, the lights follow what's on screen, many times a second,
with every step from the screen to the bulb kept as short as Lueur can make
it ([how](#keeping-the-delay-down)). You sketch your room, place the screen and drop
each light where it really stands: a lamp right behind the screen mirrors
its own slice of the picture, one across the room glows softly with the
whole scene. On Windows it starts by itself when a game or a video goes
fullscreen, gives every light back what it was showing when it ends, and
reads HDR screens without washing them out
([details below](#4-follow-the-screen)).

Lueur only reads the screen, the way OBS or Discord do, so it is safe to run
next to anti-cheat ([details below](#competitive-games-and-anti-cheat)). It
is a tray app that installs without admin rights and keeps itself up to
date.

## A look around

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/lighting-dark.png" alt="The Lighting page: every light as a card with what it does and its own switch, the saved scenes, which fold away, and beside them the settings of the whole room or of one light: the modes, still and animated, each a photograph of the same room in its light, and their brightness.">
      <p><b>Lighting</b>: switch each light, give the whole room or one
      light a mode and a brightness, or bring back a scene you saved.</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/room-dark.png" alt="The Room page: a floor plan with the screen, the seat and the lights.">
      <p><b>Room</b>: a floor plan you draw on. Drag the lights, the corners
      and the screen; the glows show what each light will mirror.</p>
    </td>
  </tr>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/bulbs-dark.png" alt="The Devices page: two bulbs found on the network, and the lights in the room, each lit card in its own light.">
      <p><b>Bulbs</b>: Lueur finds the bulbs on your network. Identify one
      to see which is which, then give it a place in the room.</p>
    </td>
    <td width="50%">
      <img src="docs/screenshots/settings-dark.png" alt="The Settings page: following fullscreen games and videos, the screen, the music's sound source, language and startup.">
      <p><b>Settings</b>: following fullscreen games, the sound the music
      follows, English or French, and start at login.</p>
    </td>
  </tr>
</table>

## Get started

### 1. Install

Grab the file for your system from the
[latest release](https://github.com/Alegzandr/lueur/releases/latest):

| System | File | What to do |
|---|---|---|
| **Windows** | `Lueur_…_windows_x64_setup.exe` | Run it. Lueur installs itself for your account (no admin rights, no wizard) and opens. |
| **macOS** | `Lueur_…_macos_universal.zip` | Unzip it and move **Lueur** to *Applications*. |
| **Linux** | `Lueur_…_linux_x86_64.AppImage` | Make it executable (`chmod +x`) and run it. |

From then on Lueur **updates itself**: each launch checks for a new version,
verifies its signature and installs it before the app opens. It only ever
moves forward: an older version is refused, even one properly signed.

The release process can sign and notarize the Mac app once an Apple
developer certificate is set up, but the Mac app published so far is not
signed. The first launch needs your go-ahead in *System Settings → Privacy
& Security*, and after an update macOS may ask again for the microphone
(Music effect) and for the Keychain where Lueur keeps its key.

### 2. Add your bulbs

Open **Devices**: Lueur searches your network straight away. Add the bulbs you
want; **Identify** makes one flash so you know which is which.

Some bulbs need one thing first:

| Bulbs | Before searching |
|---|---|
| Yeelight, Govee | Turn on **LAN Control** in their phone app. |
| Philips Hue | Press the button on the bridge when Lueur asks. A bridge paired with Lueur 0.11 or older is offered to pair again: its lamps then stream, quick enough for the music. |
| Nanoleaf | Hold the controller's power button for 5 to 7 seconds when Lueur asks. |
| Smart Life / Tuya | Use **Smart Life** on the Devices page ([see below](#smart-life--tuya-bulbs)). |

Motorised curtains and shutters are found and added on the same page. What
some need first is in [their table](#curtains-blinds-and-shutters). They are
moved from a page of their own, **Curtains**, right under Lighting.

### 3. Place them in the room

Open **Room**. Drag the **screen** to where your monitor is, drag **You** to
your seat to turn the screen towards you, and drag each **light** to where it
really stands. New bulbs start in a row behind the screen, the most common
setup.

The column beside the plan lists the lights, the screen and the walls. Pick
a light to rename it, set its height or find its bulb; add one with *Add
light*. The wall paint is there too, and the corners, folded under *Corners*,
with *Add corner* and *Reset shape*.

Each light also has a **height** (floor to ceiling), which picks the part of
the picture it follows: a lamp on the floor mirrors the bottom of the screen,
one on a shelf the top.

### 4. Follow the screen

Back on **Lighting**, click the **Screen** tile (or press
<kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>Enter</kbd>), then launch a game or a
film. On Windows you can skip this step: with *Follow fullscreen games and
videos* on (the default, in **Settings**) it starts and stops by itself when
a game or a video goes fullscreen on the screen it reads; a video fullscreen
on another screen leaves the lights alone.

The lights follow the shot, not every small movement in it: while a scene
stays the same and only someone or the camera moves a little, each bulb keeps
its colour, and only its brightness follows. A new shot changes it at once.
A grey or near-black picture gives a white of the matching warmth rather than
a faint tint, so a night scene does not turn the room lavender.

With HDR on in Windows, Lueur reads the colours as they are composed
and matches them to your *SDR content brightness* setting, so they don't come
out washed out the way an HDR screen often looks in screen sharing. There is
nothing to set: an *HDR* tag on the Screen tile shows when it is so.

When a film or video doesn't fill the screen (a wide film with bands above
and below it, a 16:9 video on an ultrawide screen), Lueur leaves the
black bars out after a couple of seconds, so the lights near those edges
follow the picture instead of going dark. Subtitles or a player's controls in
a bar don't bring it back. This is always on; there is nothing to set.

*Dark scenes*, in **Settings**, sets how much a dark picture lights the room:
*Lit* (the default) keeps some light on even in a night scene, *As on screen*
gives the room the same share of light the screen gives, and *Balanced* sits
between them. *Colour strength* sets how much the lights strengthen the
picture's colours, from *As on screen* to *Vivid*: bulbs tend to wash out a
screen's colours, so a little extra is on by default.

No light flashes more than three times a second, and neither does the room
when lights take turns, like a siren flashing left and right. A sudden glare,
such as a flashbang, takes a tenth of a second to reach full brightness, and
longer when the picture keeps flashing. This protection is always on and
cannot be turned off, whatever plays and whatever a configuration file says.

If the screen can't be read for a while (screen sharing stopped on Linux, a
display gone), the Screen tile says so, and the lights keep their colour
until it's back. Films from apps that protect their picture, such as the
Netflix or Disney+ apps, come out black to every screen capture, Lueur's
included: the lights then stay dim.

## Supported bulbs

| Family | Status |
|---|---|
| Yeelight Color | ✅ tested |
| Smart Life / Tuya colour bulbs | ✅ tested (v3.3) |
| Philips Hue (through the bridge) | supported, not yet tested on hardware. White Ambiance lamps show the white nearest to each colour |
| WiZ | supported, not yet tested on hardware |
| LIFX | supported, not yet tested on hardware |
| Govee (LAN Control on) | supported, not yet tested on hardware |
| Nanoleaf Shapes, Canvas, Elements, Lines, Light Panels (up-to-date firmware) | supported, not yet tested on hardware. Not the Essentials bulbs and strips, which have no local API |

Everything is driven over your local network; no cloud is involved once a
bulb is set up. Tried one of the untested families? An
[issue](https://github.com/Alegzandr/lueur/issues) saying how it went helps a
lot.

### Smart Life / Tuya bulbs

Tuya bulbs only obey apps that know their *local key*, which the Smart Life
app keeps to itself. **Smart Life** on the Devices page fetches it once:

1. In the Smart Life app, open **Me → ⚙ → Account and Security → User Code**
   and type that code into Lueur.
2. Scan the QR code Lueur shows from the Smart Life app, and confirm.
3. Lueur lists the colour bulbs in your homes and keeps each one's id and
   local key, then signs out. No account token is stored; everything after
   that is local.

Bulbs someone shared with you one by one aren't visible this way: ask their
owner to add you to their home instead.

A Tuya bulb takes about ten colours a second, fewer than the other families.
In the music show and with Screen it changes colour as often as it can,
straight to each new colour rather than fading, so it keeps up with the
others in coarser steps.

### Curtains, blinds and shutters

None of these has been tested on real hardware yet: they are written from
the makers' documentation and the open projects that drive them.

| Family | Before adding them |
|---|---|
| Somfy TaHoma, TaHoma switch, Connexoon | In the TaHoma app, open the page of your box and tap its PIN 7 times to turn on Developer Mode, then *Generate a token* and copy it into Lueur. |
| Motion Blinds (Brel, Coulisse, Dooya, Bloc Blinds) with a Wi-Fi bridge | In their app, open *About* and tap the screen 5 times: copy the 16-character key into Lueur, dashes included. |
| Smart Life / Tuya Wi-Fi curtains | Import them with **Smart Life**, [like the bulbs](#smart-life--tuya-bulbs). |
| IKEA DIRIGERA | Press the action button under the hub when Lueur asks. |
| Bond Bridge | Unplug it and plug it back in when Lueur asks. |
| Shelly in cover mode (2PM, Pro 2PM, 2.5) | Nothing. One locked with a password is not listed. |
| Hunter Douglas and Luxaflex PowerView (with a hub or gateway) | Nothing. |

- They are added on the **Devices** page, then listed on the **Room** page,
  where each is renamed and removed. They are moved from the **Curtains**
  page, where each is drawn as a window: pull its shutter up or down to where
  you want it, or press open, stop or close beside it. *Open all*, *Stop all*, *Close
  all* and *All to favourite* stand above them.
- Each can have a favourite position: bring it there, press the pin to
  keep it, and *Favourite* brings it back. A star marks its level. With TaHoma the favourite
  is the *My* position of the motor itself: Lueur reads it, goes to it and,
  on two-way motors, sets it, so the wall remote goes there too. Bond shades
  with a *Preset* and Motion Blinds motors with a third limit go to theirs,
  recorded with their remote. For the others Lueur keeps the position, and
  exports and shares it with the curtain.
- A motor only moves when you ask: from its card, from the tray or with a
  scene. No effect, timer or fullscreen game ever moves one.
- The shutter is pulled for motors that take a position. The others, such as
  one-way Somfy RTS motors, open, stop and close, and their card says the
  position is unknown.
- Gates, garage doors, awnings, pergolas and windows are never listed, so
  *Close all* cannot reach them.
- Curtains are in the room's list, not on its plan. **Share** sends them to
  another computer with the bulbs, and the configuration file holds them,
  with their tokens and keys: they move there at once. One that came without
  (from a file or a Lueur older than this) says *Not linked to this computer
  yet* until its hub is paired there, or Smart Life signed in to.
- Not supported: the first, square TaHoma box and the Somfy Connectivity
  Kit, which have no local API, and SwitchBot, Aqara, Netatmo (Bubendorff)
  and Velux Active, which need a cloud account, Bluetooth or Matter.

## Everyday use

- **Tray.** On Windows and macOS, closing the window keeps Lueur in the
  tray. Turn off *Keep running when closed* in Settings and closing quits
  instead. The tray menu says what the lights show, starts and stops Screen
  and the effects, applies a mood and, when the room has some, opens or
  closes all the curtains, so you never have to leave a game.
  Once an update is installed, it also restarts Lueur into it. Linux has no
  tray yet: there, closing the window quits Lueur.
- **Sleep timer.** While it runs, Lueur stays in the tray even when closing
  the window would quit it, and keeps the computer from going to sleep by
  itself (on Windows and macOS). Shut the computer down and the lights stay
  on.
- **Quitting.** A light playing Rainbow, Sunset, Ocean or Candle goes on
  playing it by itself until Lueur is back, the way its own app would: a
  Yeelight, a Tuya bulb or Nanoleaf panels play the show's colours in a
  loop, a WiZ bulb its matching scene (True colours, Sunset, Ocean,
  Candlelight), a LIFX bulb sways between two of the colours, and a Hue lamp
  plays its colour loop for Rainbow. The rest settle on a warm white: the
  screen and the music need Lueur to see and hear, and a Govee light
  takes no loop over the network.
- **Scenes.** A scene keeps what every light does and where the curtains
  and shutters stand, and brings both back. Curtains added since, or whose
  position was not known, are left as they are.
- **At login.** *Open at login* and *Start hidden in the tray* in Settings
  (on Linux, without a tray, Lueur opens its window); each light picks up
  the effect it was left playing.
- **Keyboard.** <kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>1</kbd>–<kbd>6</kbd>
  switches page, <kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>Enter</kbd> starts or
  stops. On the room plan, arrows nudge the selection (<kbd>Shift</kbd> for
  bigger steps), <kbd>Delete</kbd> removes it, <kbd>Esc</kbd> deselects, and
  holding <kbd>Shift</kbd> while turning the screen snaps to 15°.
- **Mistakes.** Removing a light can be undone, and the room plan has undo and
  redo. A change to the room while effects play reaches them by itself:
  they restart on the new room a moment after you stop moving things.
- **Music.** On Windows the Music effect listens to the computer's own sound,
  so it follows any song or game: the default output, another one, or only
  what one application plays (Settings, *Sound source*), so a call or a
  notification stays out of the show. On macOS and Linux it listens to the
  microphone, or another input. It hears the kick, the snare and the
  hi-hats apart, finds the tempo (from the snares and the strums too, in a
  song without a kick), and sends each beat early by however long each
  bulb takes to show it, so every light lands with the sound together.
  With Bluetooth headphones or a TV's speakers, *Sound delay* in Settings
  holds the lights back as long as the sound takes to reach you. It plays
  the same whatever the volume, in Windows or in the player, while a quiet
  passage still reads as quiet. It plays like a lighting desk: the colours
  hold through each phrase and change as the next one lands, where the
  song's own phrases start, the room rests in one colour and the beats
  strike in another, from near dark, each hit fading out just before the
  next beat. Each light gets a part from where it stands: the quick ones
  near the screen punch the beat in patterns that travel across the room,
  from side to side or from the middle out (and along a strip, a gradient
  lightstrip or a Nanoleaf layout, segment by segment), slow bulbs and
  lamps out in the room wash it in colour, and a light at the ceiling
  answers the snare. A
  breakdown rests in one deep colour, a build's chase quickens and climbs
  to white, and the drop lands on every light at once, into new colours.
  White flashes can be turned off, and never come more than three a
  second.
- **Several computers.** Lueur can run on every computer in the house. Each
  one tells the others which bulbs it drives, and whoever changes a light
  last has it. Start an effect on a light another computer plays on and it
  plays from yours at once: the light shows *On* and your computer's name on
  the other, and waits there, picking up again as soon as you let go, or
  when *Take over* is pressed there. Set a light by hand (its brightness, a
  colour, a mood, on or off) and the other computer stops its effect on
  that light and shows what you set, as you set it. What Lueur sets by
  itself, like a light going back to its colour after an effect, shows on
  every computer too, and a computer that was off or asleep catches up on
  what changed as it starts or wakes. Nothing Lueur starts by
  itself, like following a fullscreen game or the natural light, ever takes
  a bulb from another computer, and the sleep timer only puts out the
  lights it drives. A Yeelight that another app streams to is left alone
  the same way. Every computer needs this version or later for it.
- **Sending your bulbs and curtains to another computer.** On the computer that
  receives, open **Share** and turn on *Visible*: for ten minutes the other
  computers running Lueur on the network see it by its name. On yours, open
  **Share**, and next to that name press *Send my bulbs and curtains*. The other
  computer shows who sends what, by name and brand, and adds it all or
  refuses it in one go. A bulb it already has keeps its place on its
  plan and takes the new name and details; a new one is added to the room,
  to place on the plan. A curtain it already has only takes the new name.
  Only the bulbs and the curtains travel, with their names: each computer
  keeps its own room. What they need to be driven goes with them (the Hue
  key, the TaHoma token, the Smart Life keys), so they work there at once,
  with nothing to pair again. It is encrypted for the computer you picked:
  both screens show the same code, so check it if others share your network.
  A computer with an older Lueur gets no key and has to pair, on the
  **Devices** page. A pairing it already has is kept, unless its curtain hub
  now refuses it.
- **Backup.** **Share → By file** exports your setup to a file and imports
  it back, to keep a copy or move to another computer. The file holds the
  whole configuration, room, curtains and keys included, so nothing has to be
  paired again on the other computer. The file is not encrypted: whoever has
  it can control your devices from your network, so only give it to someone
  you trust. An import keeps the pairings already made on this computer.

## How the room mapping works

The room is a top-down floor plan, and the screen faces where you sit. For
each light Lueur reads three things off the plan:

- **Sideways position** picks the horizontal slice of the picture it mirrors.
- **Height** picks the vertical band.
- **Distance** widens that region: tucked behind the panel, a light mirrors a
  tight slice; out across the room, the whole picture. Far lights are also
  dimmer and calmer, because a far wall that flickers at 60 Hz reads as a
  fault.

A light with several segments uses them. A strip or a gradient lightstrip on
the back of the screen follows the rim of the picture, from the bottom of its
left side, across the top, to the bottom of its right side; one under the
screen follows the bottom of the picture across its whole width, and one
above it the top; one elsewhere in the room follows the part of the picture in front of the
stretch of wall it lights.

A Nanoleaf layout plays the way it hangs, turned as you turned it in the
Nanoleaf app: across, its panels mirror the picture from left to right; one
taller than it is wide mirrors it from the bottom up.

Neighbouring lights hand over gradually when something bright crosses between
them, and colours are mixed the way light mixes, so reds and blues stay vivid
instead of turning muddy.

## Keeping the delay down

A light that follows the screen or the music only convinces if it keeps up,
so Lueur shortens every step between the picture or the sound and the bulb:

- **Reading the screen.** On Windows the screen is read through Desktop
  Duplication, the API OBS uses, and the picture is shrunk on the graphics
  card before it reaches the processor; on Linux it is shrunk as it arrives.
  Each update takes the latest picture shown, and on a still screen Lueur
  waits for the next one instead of reading the same one again.
- **Reaching the bulbs.** Each family gets its quickest way in. Yeelight
  bulbs run in *music mode*, a direct connection with no rate limit. Hue
  lamps are streamed to through the bridge's Entertainment API rather than
  sent one command at a time, and Nanoleaf panels take a stream too. WiZ,
  LIFX and Govee get a single network packet per colour. A Tuya bulb, which
  takes about ten colours a second, goes straight to each new colour instead
  of fading.
- **No fade left behind.** A bulb's fade never lasts longer than the gap to
  the next colour, so a bulb never chases a colour it has no time to reach.
- **All together.** Bulbs don't answer at the same speed: a Yeelight shows a
  colour in a few hundredths of a second, a Hue lamp behind its bridge takes
  several times that. The quick ones wait for the slowest, so a cut on
  screen reaches the whole room at once instead of rippling across it. A
  lamp too slow to strike, such as a Hue lamp the bridge can't stream to, is
  not waited for: it would hold the whole room back.
- **Ahead of the beat.** A beat, unlike the next picture, can be seen
  coming. The Music effect sends each one early by however long each bulb
  takes to show it, so every light lands with the sound, and *Sound delay*
  covers headphones or speakers that are late themselves.

There is no measured figure yet: the delay you see depends on the bulbs, the
network and the computer.

## Competitive games and anti-cheat

Lueur is built to run next to Vanguard, Easy Anti-Cheat, BattlEye, FACEIT and
the like without looking like a cheat:

- **Desktop capture only.** It reads whole monitors with the same system APIs
  as OBS and Discord. It never captures a game window directly.
- **Hands off the game.** No access to the game process, no memory reads, no
  injection, no hooks, no driver. Even when the Music effect follows one
  application's sound, Windows' audio service does the listening: Lueur
  never opens that application.
- **Output only.** No simulated keyboard or mouse input and no global
  hotkeys. The only output is colour sent to bulbs on your network.
- **No overlay.** Nothing is ever drawn over the game.

If a game hides itself from capture, the bulbs simply see a black screen;
switching the game to *borderless windowed* usually fixes it. Lueur never
tries to get around that.

On Windows the program is `lueur-app.exe`. Overwolf knows a game by the name
`lueur.exe`, so with the old name Outplayed and other Overwolf apps took
Lueur for that game and ended the recording of the one being played.

## Privacy

Lueur talks to your bulbs and curtains on your local network, and only at private
addresses. Beyond that it sends exactly two kinds of traffic: the update
check to GitHub over HTTPS, and Tuya's sign-in while you import Smart Life
bulbs or curtains. That sign-in identifies itself with the app id Home Assistant uses
with Tuya, as Lueur has none of its own yet.

While it plays an effect, and for a few seconds after a light is set,
Lueur also broadcasts to your local network, about once a second,
which bulbs it drives, what you set them to and the computer's name, so
other computers running Lueur leave them alone and show the same (UDP port
47474). As it starts or wakes, it asks them what the lights were last set
to, and they answer the same way. Nothing secret goes out, and nothing Lueur hears is sent on to a
bulb: a forged message can at most make a light wait or stop its effect,
and change what the window says the light was set to, which your next
change or *Take over* overrides.

On your network, a Hue bridge is reached over HTTPS, and only ever with
the certificate it showed the first time Lueur saw it (at pairing, or for
a bridge paired with an older version, at its usual address). Nothing
vouches for that first sight: Lueur trusts it, then holds the bridge to
it. A bridge that does not answer over HTTPS is not paired, except the
first, round bridge, which has no HTTPS. That one and Nanoleaf controllers
only speak plain HTTP, so their credentials cross your network
unencrypted, and only to the address they were paired at. A bridge or
controller that turns up at a new address without proving who it is gets
nothing: the Devices page offers to pair it again with its button, or, when
nothing is pinned for it, to confirm that it is yours. A Hue bridge that
shows another certificate than its own can only be paired again.
Yeelight, WiZ, LIFX and Govee bulbs take commands from anyone on the
network, by design. Tuya bulbs get commands encrypted with their local
key, which itself never crosses the network, sent to wherever the bulb
was last found.

For curtains, a TaHoma box and a DIRIGERA hub are held the same way to the
certificate they showed at pairing. A Bond Bridge only speaks plain HTTP,
so its token crosses your network unencrypted. The key of a Motion Blinds
bridge never crosses it: Lueur only sends proof that it has it. Shelly
relays and PowerView hubs take commands from anyone on the network.

Bulb, bridge and curtain hub credentials leave this computer only when you send
them: with your bulbs and curtains, encrypted for the computer you picked in
**Share**, or in a configuration file you export, which is not encrypted. On disk they are encrypted, with a key kept in your system's
keyring (Credential Manager on Windows, the Keychain on macOS, the Secret
Service on Linux). Without a keyring, on a Linux session with no Secret
Service for instance, they stay unencrypted in the settings file, which only
your account can read, and Settings says so.

Settings live in a `lueur` folder in your user config folder (`%APPDATA%` on
Windows, `~/Library/Application Support` on macOS, `~/.config` on Linux).

## Uninstalling

- **Windows:** *Settings → Apps → Installed apps → Lueur → Uninstall*. This
  removes everything but your settings.
- **macOS / Linux:** delete the app or the AppImage.

To remove your settings too, delete the `lueur` folder listed under
[Privacy](#privacy).

## Roadmap

- WLED.
- Testing the curtain and shutter families on real hardware, then Velux
  (KLF 200) and Lutron.
- Testing WiZ, LIFX, Govee, Hue and Nanoleaf on real hardware.
- Optional per-light manual zone override.
- Multi-monitor spanning and per-zone brightness curves.

## Contributing

Building from source, the architecture, the logs and the release process
are in [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). To add a bulb family,
see [docs/ADDING_A_FAMILY.md](docs/ADDING_A_FAMILY.md).

## License

MIT, see [LICENSE](LICENSE).
