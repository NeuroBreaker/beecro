# Beecro

Bee Swarm Simulator macro for Linux.

## How it works

Beecro starts a nested Sway compositor, launches Nightcap (the Roblox client)
inside a bubblewrap sandbox on that compositor and injects input with the
`zwp_virtual_keyboard_v1` and `zwlr_virtual_pointer_v1` Wayland protocols.

Because all input goes to the nested compositor — not to the desktop session —
the game keeps gathering while you use your real desktop for something else.

The gather helper is a standalone process (`beecro --gather ...`). Pause and
Stop only tell it to release the pressed key and the mouse button — the helper
and its virtual devices stay alive until the application exits. This avoids
reinstalling the keymap in Nightcap on every Start, which could crash the game.

## Gather patterns

The movement routes are adapted from [Natro Macro](https://github.com/NatroTeam/NatroMacro)
(GPL-3.0) `patterns/*.ahk`. A route is a sequence of legs: which keys to hold
and how far to walk. Distances are expressed in tiles (Natro uses 4 studs = 1
tile); **Hold (ms)** is the time needed to walk one tile, so a leg of N tiles
holds its keys for N × Hold. Diagonal legs hold two keys at once.

Available patterns:

- **Snake** — long left/right sweeps, one tile forward/back between lines.
- **Lines** — long forward/back sweeps, one tile sideways between lines.
- **Squares** — squares that grow by one tile on every repetition.
- **Diamonds** — diamond outlines walked diagonally.
- **Fork** — parallel forward/back strokes with tight sideways steps.
- **Stationary** — Beecro-specific: holds the left mouse button without moving.

The character starts in the middle of the configured field. If a leg would
cross an edge, its keys are mirrored and the leg is walked in the opposite
direction, so the macro never leaves the `Columns × Rows` field.

The left mouse button is held for the entire time the helper is running.

## Usage

Install `sway`, `bwrap` and the Nightcap executable, then run Beecro in a
Wayland session:

1. Press **Connect** to start the nested compositor and the game.
2. Adjust **Columns**, **Rows**, **Hold** and **Pattern** on the Gather page.
   **Columns** and **Rows** describe the field size, **Hold** is the time per
   tile — tune it to the movement speed of your character. Keys follow one
   another without any idle delay.
3. Press **Start** to begin gathering, **Pause** or **Stop** to release the
   input. **Pause** keeps the current route position, while **Stop** also
   resets it. Both keep the helper (and its virtual devices) alive; the next
   **Start** applies the current **Columns**, **Rows**, **Hold** and
   **Pattern** values from the page without recreating the game's keymap.

The helper can also be started directly from the command line:

```
beecro --gather <WAYLAND_DISPLAY> <columns> <rows> <hold_ms> <pattern>
```

For example, `beecro --gather wayland-1 6 5 320 Snake`.

The field is intentionally a fixed, bounded pattern: Beecro does not inspect
the game screen or make AI decisions.

## Credits and license

Pattern routes are adapted from [Natro Macro](https://github.com/NatroTeam/NatroMacro),
which is licensed under GPL-3.0. See `NOTICE` for details. If you distribute a
derived version of this project, the GPL-3.0 obligations for the adapted
pattern logic apply.
