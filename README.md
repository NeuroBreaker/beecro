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

## Gather pattern

The macro walks a rectangular field in a boustrophedon (lawn-mower) pattern:

- `D` across the field, then `W` one row, then `A` back, then `W` again;
- at the top edge it turns around and walks down with `S`;
- the navigator tracks its cell coordinates, so it never steps outside the
  configured field.

The left mouse button is held for the entire time the helper is running.

## Usage

Install `sway`, `bwrap` and the Nightcap executable, then run Beecro in a
Wayland session:

1. Press **Connect** to start the nested compositor and the game.
2. Adjust **Columns**, **Rows** and **Hold** on the Gather page. They
   describe the field size and how long each W/A/S/D press lasts; tune them
   to the movement speed of your character. Keys follow one another without
   any idle delay.
3. Press **Start** to begin gathering, **Pause** or **Stop** to release the
   input. Both can be resumed with **Start** without restarting the helper.

The field is intentionally a fixed, bounded pattern: Beecro does not inspect
the game screen or make AI decisions.
