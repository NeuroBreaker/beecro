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

Multiple accounts can run at the same time. The **Account** selector at the top
of the window switches between six account pages. Each account has its own
individual settings (field, sprinkler, pattern, columns/rows, hive slot, OCR
options and base speed), its own **Connect** nested compositor/game instance
and its own
gather helper, so they can be started, paused and stopped independently. Each
account's Nightcap profile is isolated under
`~/mocktail/accounts/account-<n>/` (`config`, `data`, `state`, `cache`), so
every instance can stay logged into a different Roblox account.

## Gather patterns

The movement routes are adapted from [Natro Macro](https://github.com/NatroTeam/NatroMacro)
(GPL-3.0) `patterns/*.ahk`. A route is a sequence of legs: which keys to hold
and how far to walk. Distances are expressed in tiles (Natro uses 4 studs = 1
tile); the helper converts them to time using the live movement speed. Diagonal
legs hold two keys at once.

Available patterns:

- **Snake** — long left/right sweeps, one tile forward/back between lines.
- **CornerXSnake** — Natro Macro's default for most fields: a 24-leg route of
  8-tile sweeps, 2-tile shifts and two diagonal crossings. Starts from a field
  corner.
- **Lines** — long forward/back sweeps, one tile sideways between lines.
- **Squares** — squares that grow by one tile on every repetition.
- **Diamonds** — diamond outlines walked diagonally.
- **Fork** — parallel forward/back strokes with tight sideways steps.
- **Stationary** — Beecro-specific: holds the left mouse button without moving.

On the **Settings** page enter your **Base BSS speed (studs/s)** — the BSS
Settings movement speed without temporary buffs (default 28) — and your
**Roblox sensitivity** (`MouseSensitivity`, 1 = game default). Higher
sensitivity shortens the camera-key hold used for route turns proportionally,
so the same `Comma`/`Period` rotation lands at the same angle. Every 200 ms the
helper reads the buff bar with `grim` and applies Natro Macro's speed
correction to Haste stacks, Coconut Haste, Bear Morph, Haste+, Oil and Super
Smoothie, so walking time adapts when buffs appear or expire. The buff-bar
detection expects a 1920-wide BSS HUD (Display Scale 100%) and Shift Lock off.

The character starts in the middle of the configured field after arriving from
the respawn route. With **CornerXSnake** it first walks to a field corner: on
Pine Tree Field it follows Natro Macro's Upper Left sprinkler approach
(forward 7.875 tiles, left 5.5125 tiles, then one Left camera turn), and on
other fields it walks to the bottom-left corner of the `Columns × Rows` area.
If a leg would cross an edge, its keys are mirrored and the leg is walked in
the opposite direction, so the macro never leaves the `Columns × Rows` field.

The left mouse button is held while gathering.

## Field selection and travel routes

Select the farm **Field** on the Gather page. Beecro uses Natro Macro's
`paths/gtf-*.ahk` routes adapted to distance-based movement and live speed:

- **Bamboo**, **Blue Flower**, **Cactus**, **Clover**, **Mountain Top**,
  **Pine Tree**, **Pineapple**, **Pumpkin**, **Rose**, **Spider**,
  **Strawberry** and **Stump** use the Cannon branch (ramp, cannon launch and
  field-specific steering/rotation).
- **Coconut**, **Dandelion**, **Mushroom**, **Pepper** and **Sunflower** have
  no Cannon branch in Natro Macro and use their walking paths.

The fields correspond to Natro's field list (17 fields). Travel uses the
default post-respawn camera direction and Shift Lock off, like the rest of the
macro. Changing the field before **Start** makes the helper respawn and follow
the new field's route.

## Sprinklers

Choose **Sprinkler** on the Gather page. After reaching the field, and before
starting the gather pattern, the helper places the selected sprinkler. Put the
sprinkler item in hotbar slot `1`.

- **None** skips sprinkler placement.
- **Basic** and **Supreme** press `1` once.
- **Silver**, **Golden** and **Diamond** jump, press `1` while airborne, move
  between placements as in Natro Macro and place 2, 3 or 4 sprinklers
  respectively.

## Full backpack detection

While gathering, the helper periodically reads the **Pollen** counter from the
top-centre HUD with `grim` and `tesseract`:

```
Pollen <current>/<capacity>
```

Installing `grim` and `tesseract` (with the `eng` traineddata) is required for
this feature; `grim` is also used to detect the cannon prompt on Cannon
routes. If OCR fails, gathering continues and the helper logs a throttled
warning instead of crashing.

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
   the ramp, then follows the selected field's Natro route (jumping to the
   cannon prompt where the Cannon branch is used, or walking the field path);
5. places the selected sprinkler (if any) with the same jump/placement sequence
   as on the initial Start;
6. re-presses the left mouse button, resets the gather route and continues the
   configured pattern from the centre of the field.

The same respawn and travel sequence also runs on the first **Start** and on
**Start** after a **Stop**, before the selected pattern starts moving. That
guarantees the character is at the selected field regardless of where it was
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

1. Pick an **Account** page, then press **Connect** to start its nested
   compositor and game. Repeat for other accounts to run them simultaneously.
2. On the **Settings** page enter that account's base BSS movement speed
   (without temporary buffs). On the Gather page choose the farm **Field** and
   **Sprinkler**, and adjust **Columns**, **Rows**, **Pattern**, **Hive slot**
   and the OCR options. **Columns** and **Rows** describe the field size. Keys
   follow one another without any idle delay.
3. Press **Start** to respawn, travel to the selected field and begin gathering;
   use **Pause** or **Stop** to release the input. **Pause** keeps the current
   route position, while **Stop** resets it and makes the next **Start**
   respawn and travel to the field again. Both keep the helper (and its
   virtual devices) alive; the next **Start** applies all current values from
   the page without recreating the game's keymap.

The helper can also be started directly from the command line:

```
beecro --gather <WAYLAND_DISPLAY> <columns> <rows> <base_speed> <pattern> \
       [hive_slot] [ocr_interval_ms] [full_percent] [on|off] [field] [sprinkler] \
       [sensitivity]
```

For example, `beecro --gather wayland-1 6 5 32.2 Snake 6 5000 100 off
Sunflower Supreme` disables OCR, travels to Sunflower Field and places a
Supreme sprinkler, while the shorter `beecro --gather wayland-1 6 5 32.2 Snake`
enables OCR with the defaults (hive slot 6, OCR every 5000 ms, full at 100%,
Pine Tree Field, no sprinkler). Compact field names are `Bamboo`, `BlueFlower`,
`Cactus`, `Clover`, `Coconut`, `Dandelion`, `MountainTop`, `Mushroom`, `Pepper`,
`PineTree`, `Pineapple`, `Pumpkin`, `Rose`, `Spider`, `Strawberry`, `Stump` and
`Sunflower`; sprinkler names are `None`, `Basic`, `Silver`, `Golden`, `Diamond`
and `Supreme`; the optional sensitivity is the Roblox `MouseSensitivity`
value (default `1.0`).

The movement patterns are bounded to the configured field. Screen inspection
is limited to reading the Pollen counter, the top-left speed-buff strip and the
cannon prompt; no automated game decisions are made beyond movement timing,
the configured full-backpack reset and travel.

## Credits and license

Pattern routes and the field travel/respawn logic are adapted from
[Natro Macro](https://github.com/NatroTeam/NatroMacro), which is licensed under
GPL-3.0. See `NOTICE` for details. If you distribute a derived version of this
project, the GPL-3.0 obligations for the adapted logic apply.
