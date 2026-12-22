# Beecro

Bee Swarm Simulator macro for Linux.

## How it works

Beecro starts a nested Sway compositor, launches Nightcap (the Roblox client)
inside a bubblewrap sandbox on that compositor and injects input with the
`zwp_virtual_keyboard_v1` and `zwlr_virtual_pointer_v1` Wayland protocols.

Because all input goes to the nested compositor — not to the desktop session —
the game keeps gathering while you use your real desktop for something else.

The gather helper is a standalone process (`beecro --gather ...`). Pause and
Stop only tell it to release the pressed keyboard keys and the mouse button —
the helper and its virtual devices stay alive until the application exits.
This avoids reinstalling the keymap in Nightcap on every Start, which could
crash the game.

## Gather patterns

The movement routes are adapted from [Natro Macro](https://github.com/NatroTeam/NatroMacro)
(GPL-3.0) `patterns/*.ahk`. A route is a sequence of legs: which keys to hold
and how far to walk. Distances are expressed in tiles (Natro uses 4 studs = 1
tile); the helper converts them to time using the live movement speed. Diagonal
legs hold two keys at once.

Available patterns:

- **Snake** — long left/right sweeps, one tile forward/back between lines.
- **Lines** — long forward/back sweeps, one tile sideways between lines.
- **Squares** — squares that grow by one tile on every repetition.
- **Diamonds** — diamond outlines walked diagonally.
- **Fork** — parallel forward/back strokes with tight sideways steps.
- **Stationary** — Beecro-specific: holds the left mouse button without moving.

On the **Settings** page enter your **Base BSS speed (studs/s)** — the BSS
Settings movement speed without temporary buffs (default 28). Every 200 ms the
helper reads the buff bar with `grim` and applies Natro Macro's speed
correction to Haste stacks, Coconut Haste, Bear Morph, Haste+, Oil and Super
Smoothie, so walking time adapts when buffs appear or expire. The buff-bar
detection expects a 1920-wide BSS HUD (Display Scale 100%) and Shift Lock off.

The character starts in the middle of the configured field after arriving from
the respawn route. If a leg would cross an edge, its keys are mirrored and the
leg is walked in the opposite direction, so the macro never leaves the
`Columns × Rows` field.

The left mouse button is held while gathering.

## Full backpack detection and Pine Tree Field

While gathering, the helper periodically reads the **Pollen** counter from the
top-centre HUD with `grim` and `tesseract`:

```
Pollen <current>/<capacity>
```

Installing `grim` and `tesseract` (with the `eng` traineddata) is required for
this feature; `grim` is also used to detect the cannon prompt on the way to
Pine Tree Field. If OCR fails, gathering continues and the helper logs a
throttled warning instead of crashing.

**Detect full backpack (OCR)** enables the check. **OCR every (ms)** controls
how often the screen is read and **Full at (%)** is the fill level that
triggers the reset; **Hive slot** (1–6) tells the travel route which hive slot
belongs to the character. A higher **Full at (%)** triggers later (100 means
literally full). OCR runs in a background thread so it never blocks or changes
the timing of movement keys.

When the backpack reaches the threshold, the helper:

1. stops the current pattern leg and releases all movement keys and the left
   mouse button;
2. sends `Esc`, `R`, `Enter` with pauses to respawn the character, then waits
   for the respawn;
3. respawns directly at the character's hive and presses `E` to convert the
   full backpack into honey. With OCR enabled it then waits for the Pollen
   counter to drop to nearly empty (checking at least once per second, bounded
   to 120 s so a missing reading cannot block travel); with OCR disabled it
   pauses briefly instead;
4. walks forward 5 tiles and right `9.2 × HiveSlot − 4` tiles from the hive to
   the cannon ramp, jumps up to the cannon until its red prompt is detected,
   then enters and fires the cannon towards **Pine Tree Field** (Natro Macro
   Cannon branch for `gtf-pinetree.ahk`);
5. re-presses the left mouse button, resets the gather route and continues the
   configured pattern from the centre of the field.

The same respawn and travel sequence also runs on the first **Start** and on
**Start** after a **Stop**, before the selected pattern starts moving. That
guarantees the character is at Pine Tree Field regardless of where it was
when the helper was started or stopped.

OCR only re-arms its full-backpack trigger after a reading below the threshold,
so a stuck counter after conversion cannot cause an endless respawn loop. The
travel route assumes the Natro `Cannon` move method, the standard camera
direction after a fresh respawn and Shift Lock disabled.

**Pause** or **Stop** during the respawn/travel sequence immediately releases
all input. After a **Pause**, the next **Start** restarts the sequence from the
respawn so the character cannot end up halfway along the route. After a
**Stop**, the next **Start** applies the current settings and starts the same
respawn/travel sequence from scratch.

## Usage

Install `sway`, `bwrap` and the Nightcap executable, then run Beecro in a
Wayland session:

1. Press **Connect** to start the nested compositor and the game.
2. On the **Settings** page enter the base BSS movement speed (without
   temporary buffs). On the Gather page adjust **Columns**, **Rows**,
   **Pattern**, **Hive slot** and the OCR options. **Columns** and **Rows**
   describe the field size. Keys follow one another without any idle delay.
3. Press **Start** to respawn, travel to Pine Tree Field and begin gathering;
   use **Pause** or **Stop** to release the input. **Pause** keeps the current
   route position, while **Stop** resets it and makes the next **Start**
   respawn and travel to the field again. Both keep the helper (and its
   virtual devices) alive; the next **Start** applies all current values from
   the page without recreating the game's keymap.

The helper can also be started directly from the command line:

```
beecro --gather <WAYLAND_DISPLAY> <columns> <rows> <base_speed> <pattern> \
       [hive_slot] [ocr_interval_ms] [full_percent] [on|off]
```

For example, `beecro --gather wayland-1 6 5 32.2 Snake 6 5000 100 off`
disables OCR, while the shorter `beecro --gather wayland-1 6 5 32.2 Snake`
enables it with the defaults (hive slot 6, OCR every 5000 ms, full at 100%).

The movement patterns are bounded to the configured field. Screen inspection
is limited to reading the Pollen counter, the top-left speed-buff strip and the
cannon prompt; no automated game decisions are made beyond movement timing,
the configured full-backpack reset and travel.

## Credits and license

Pattern routes and the Pine Tree Field travel/respawn logic are adapted from
[Natro Macro](https://github.com/NatroTeam/NatroMacro), which is licensed under
GPL-3.0. See `NOTICE` for details. If you distribute a derived version of this
project, the GPL-3.0 obligations for the adapted logic apply.
