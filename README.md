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
individual settings (field, move method, return method, hive bees, sprinkler,
pattern and its size/repetition/invert options, hive slot, OCR options,
sensitivity and base speed), its own **Connect** nested compositor/game instance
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
  8-tile sweeps, 2-tile shifts and two diagonal crossings.
- **Lines** — long forward/back sweeps, one tile sideways between lines.
- **Squares** — squares that grow by one tile on every repetition.
- **Diamonds** — diamond outlines walked diagonally.
- **Fork** — parallel forward/back strokes with tight sideways steps.
- **Auryn** — Natro Macro's expanding infinity-loop and circle route.
- **Slimline** — short left/right sweep along a narrow line.
- **SuperCat** — paired left and right forward/back strokes.
- **XSnake** — 20-leg X route with two diagonal crossings.
- **e_lol** — alternating horizontal/vertical sweeps with diagonal spacing.
- **Stationary** — repeats Natro Macro's 10-second `Sleep 10000` in place.

Each pattern exposes Natro Macro's options on the Gather page: **Pattern size**
(`XS` = 0.25, `S` = 0.5, `M` = 1, `L` = 1.5, `XL` = 2), **Pattern reps**
(1–9), **Facing corner**, **Invert F/B** and **Invert L/R**. The options match
the formulas in Natro's `patterns/*.ahk`; `Facing corner` adds Fork's initial
forward step and e_lol's longer diagonal step. Selecting a **Field** applies
Natro Macro's `FieldDefault` values for that field: pattern, size, repetitions,
invert F/B, invert L/R and the full-backpack percentage (95%). The default
field is Sunflower (CornerXSnake, size M, 4 reps, Invert L/R on); Clover,
Stump and Cactus default to Stationary, size S, 1 rep. The **Reset field
defaults** button restores these values for the selected field. Pattern legs are
executed unconstrained in sequence from wherever the travel route leaves the
character, as in Natro Macro, without clipping or mirroring them to a field
rectangle.

On the **Settings** page enter your **Base BSS speed (studs/s)** — the BSS
Settings movement speed without temporary buffs (default 28) — and your
**Roblox sensitivity** (`MouseSensitivity`, 1 = game default). Higher
sensitivity shortens the camera-key hold used for route turns proportionally,
so the same `Comma`/`Period` rotation lands at the same angle. Every 200 ms the
helper reads the buff bar with `grim` and applies Natro Macro's speed
correction to Haste stacks, Coconut Haste, Bear Morph, Haste+, Oil and Super
Smoothie, so walking time adapts when buffs appear or expire. Fork and SuperCat
use Natro's `Walk` haste caps (99 for Fork's straight strokes and 10 for
SuperCat's forward/back strokes), so Haste does not speed those capped legs.
After placing the sprinkler at the field's Natro location, the helper applies
that field's default camera rotation. After every full pattern cycle it also
runs Natro's field drift compensation, locating the Supreme saturator's
neon-blue marker and walking back toward it when it leaves the central camera
box. The buff-bar and drift detection expect a 1920-wide BSS HUD (Display
Scale 100%) and Shift Lock off.

The left mouse button is held while gathering.

## Field selection and travel routes

Select the farm **Field** and **Move method** on the Gather page. Beecro uses
Natro Macro's `paths/gtf-*.ahk` routes adapted to distance-based movement and
live speed:

- **Bamboo**, **Blue Flower**, **Cactus**, **Clover**, **Mountain Top**,
  **Pine Tree**, **Pineapple**, **Pumpkin**, **Rose**, **Spider**,
  **Strawberry** and **Stump** have both Cannon and walking branches in Natro
  Macro. **Cannon** uses the ramp, cannon launch and field-specific
  steering/rotation; **Walk** follows Natro's walking path for that field.
- **Coconut**, **Dandelion**, **Mushroom**, **Pepper** and **Sunflower** have
  no Cannon branch in Natro Macro and always use their walking paths.

The fields correspond to Natro's field list (17 fields). **Hive bees** (0–50,
matching Natro's `HiveBees`) controls the low-bee branch thresholds in the
ported Natro `wf`/`gtp` routes (`Stump`/`Pineapple` below 12 bees, `Pine Tree`
below 25 bees). Travel uses the default post-respawn camera direction and
Shift Lock off, like the rest of the macro. Changing the field, move method or
hive bees before **Start** makes the helper respawn and follow the new route.

**To hive by** selects what happens when the backpack is full: **Walk**
(default, Natro Macro's `FieldReturnType`) follows Natro's `paths/wf-*.ahk`
route on foot back to the hive, while **Reset** respawns there directly. The
`wf` routes include the same portal, glider, yellow-cannon, `HiveBees`
(Stump/Pineapple below 12 bees, Pine Tree below 25 bees) and `MoveMethod`
branches as Natro; before walking back the helper undoes the field camera
rotation, matching Natro's gather exit. After converting at the hive, the
helper travels to the selected field again.

Natro Macro's `paths/gtp-*.ahk` (hive to planter) routes are executed by the
planter workflow described below: before each planter action the helper
respawns at the hive, follows the selected field's `gtp` route (with the
Cannon/Walk, `HiveBees` and `MoveMethod` branches) and performs the Natro
inventory/menu interaction there.

## Planters

The **Planters** page ports Natro Macro's Planter tab, trial/manual planter
workflows and planter timer state. The mode selector has three positions:

- **Off** — no planter actions are taken.
- **Automatic (Planters+)** — when the helper reaches a pattern cycle boundary
  it checks due timers, harvests due planters, and places available planters
  according to the configured nectar priorities, minimum percentages,
  allowed planters and allowed fields. The selection uses Natro's three-stage
  algorithm: fill nectar thresholds in priority order, balance the lowest
  nectar percentages, then place remaining planters in priority order. It
  follows Natro's `ba_getLastField`, `ba_getNextPlanter`, automatic harvest
  interval, harvest-full-grown, gather-field nectar sipping, only-gather-in-
  planter-field, planter-loot, full-bag conversion and `MaxAllowedPlanters`
  behavior (including reducing the maximum after repeated failed placements).
- **Manual** — each of the three planter slots has up to nine configuration
  cycles (`planter`, `field`, `Glitter`, `Timed`/`Full`). The helper plants the
  next valid cycle, harvests at the configured interval or when full grown,
  optionally uses Glitter at half growth, supports the manual loot/full-bag
  conversion options, and can hold full-grown planters (`Disable Auto-Harvest`)
  instead of harvesting them. **Gather in planter fields** rotates gathering
  between the selected planter slots using their field defaults, as in Natro's
  `nm_GoGather` override.

After arriving at a planter field the helper searches the inventory with the
embedded Natro item templates (`nm_InventorySearch`), drags the planter or
Glitter to the character, confirms the placement/harvest dialog, checks the
`3Planters` / `planteralready` / `standing` status images, and uses the same
search-around (`nm_searchForE`), planter progress-bar detection and timer
estimate formulas as Natro Macro. These checks expect the same 1920-wide BSS
HUD at Display Scale 100% as the rest of the macro and require `grim`.

The timer panel at the top of the page shows the remaining time/status of the
three planter slots and provides Natro's **Ready**, **-1HR**, **+1HR** and
**Add/Clear** actions. **Add** opens a dialog for the field, planter and
harvest delay; state is stored per account under
`$XDG_CONFIG_HOME/beecro/planters-<account>.state` (or
`~/.config/beecro/planters-<account>.state`) so the timer UI and the live
helper see the same values.

The **Blender & Wind Shrine Timers** panel below it ports Natro's three Blender
slots and two Wind Shrine slots. Each row shows the selected item, timer and
repeat count and provides **Ready**, **-1**, **+1** and **Add/Clear** actions
with Natro's item, amount and finite/infinite repeat dialog. Its state is
stored per account in
`$XDG_CONFIG_HOME/beecro/blender_shrine-<account>.state` (or
`~/.config/beecro/blender_shrine-<account>.state`). When the helper reaches a
pattern cycle boundary it checks due Blender and Wind Shrine timers, travels
with Natro's `gtc-blender`/`gtc-WindShrine` routes, and performs the same
Blender crafting/donation interaction and Shrine loot sweep as Natro before
returning to the gather field. The rest of Natro's separate timer submacro
(monsters, status and the other collect tasks) is outside this slice.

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
2. with **To hive by** set to **Reset**, sends `Esc`, `R`, `Enter` with pauses
   to respawn at the character's hive. With **Walk**, it undoes the field
   camera rotation, follows the selected field's Natro `wf` route on foot and
   then finds the player's own hive by Natro's `nm_findHiveSlot` scan (holds
   left until the `Make Honey` / `Collect Pollen` prompt is visible; if the
   prompt cannot be confirmed, the helper restarts from respawn) and restores
   the standard camera direction before traveling;
3. presses `E` at the hive to convert the full backpack into honey. With OCR
   enabled it then waits for the Pollen counter to drop to nearly empty
   (checking at least once per second, bounded to 120 s so a missing reading
   cannot block travel); with OCR disabled it pauses briefly instead;
4. walks forward 5 tiles and right `9.2 × HiveSlot − 4` tiles from the hive to
   the ramp, then follows the selected field's Natro route (Cannon branch when
   **Move method** is Cannon, walking branch when it is Walk, or the field's
   walking-only path where Natro has no Cannon branch);
5. places the selected sprinkler (if any) with the same jump/placement sequence
   as on the initial Start;
6. re-presses the left mouse button, resets the pattern iterator and continues
   the configured pattern from the field arrival point.

The respawn and travel sequence still runs on the first **Start** and on
**Start** after a **Stop**, before the selected pattern starts moving. That
guarantees the character is at the selected field regardless of where it was
when the helper was started or stopped.

OCR only re-arms its full-backpack trigger after a reading below the threshold,
so a stuck counter after conversion cannot cause an endless respawn loop. The
travel routes assume the standard camera direction after a fresh respawn or
field gather and Shift Lock disabled. **Hive bees** changes the `wf`/`gtp`
branches noted above; it does not change the `gtf` or respawn travel yet.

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
   (without temporary buffs) and Roblox sensitivity. On the Gather page choose
   the farm **Field**, **Move method**, **To hive by** and **Sprinkler**, and
   adjust **Hive bees**, **Pattern**, **Pattern size**, **Pattern reps**,
   **Facing corner**, **Invert F/B**, **Invert L/R**, **Hive slot** and the OCR
   options. On the **Planters** page choose Off/Automatic/Manual, configure
   priorities, allowed planters/fields and manual cycles, and use the timer
   panels (planters, Blender and Wind Shrine) as needed. Keys follow one
   another without any idle delay.
3. Press **Start** to respawn, travel to the selected field and begin gathering;
   use **Pause** or **Stop** to release the input. **Pause** keeps the current
   route position, while **Stop** resets it and makes the next **Start**
   respawn and travel to the field again. Both keep the helper (and its
   virtual devices) alive; the next **Start** applies all current values from
   the page without recreating the game's keymap.

The helper can also be started directly from the command line:

```
beecro --gather <WAYLAND_DISPLAY> <base_speed> <pattern> \
       [hive_slot] [ocr_interval_ms] [full_percent] [on|off] [field] [sprinkler] \
       [sensitivity] [move_method] [hive_bees] [pattern_size] [pattern_reps] \
       [facing_corner] [invert_fb] [invert_lr] [account] [return_method] \
       [planter_settings]
```

For example, `beecro --gather wayland-1 32.2 Snake 6 5000 100 off
Sunflower Supreme` disables OCR, travels to Sunflower Field and places a
Supreme sprinkler, while the shorter `beecro --gather wayland-1 32.2 Snake`
enables OCR with the Natro defaults (hive slot 6, OCR every 5000 ms, full at
95%, Sunflower Field, Supreme sprinkler, and Sunflower field defaults for the
omitted pattern options: size M, 4 reps, Invert L/R on). Compact field names
are `Bamboo`, `BlueFlower`, `Cactus`, `Clover`, `Coconut`, `Dandelion`,
`MountainTop`, `Mushroom`, `Pepper`, `PineTree`, `Pineapple`, `Pumpkin`, `Rose`,
`Spider`, `Strawberry`, `Stump` and `Sunflower`; sprinkler names are `None`,
`Basic`, `Silver`, `Golden`, `Diamond` and `Supreme`; the optional sensitivity
is the Roblox `MouseSensitivity` value (default `1.0`); move methods are
`Cannon` (default) and `Walk`; `hive_bees` is 0–50 (default `50`); pattern
sizes are `XS`, `S`, `M`, `L` and `XL`; `pattern_reps` is 1–9; the three
pattern options are `on`/`off` switches; omitted pattern options use the
selected field's `FieldDefault` (Sunflower defaults: size `M`, 4 reps,
Invert L/R `on`, Invert F/B and Facing corner `off`); the optional `account`
number (default `1`) tags every log line as `[Account <n>]`; return methods
are `Walk` (default) and `Reset`; and the final optional comma-separated
`planter_settings` token is the encoded planter configuration written by the
**Planters** page (omitted means planter mode Off with Natro's defaults).

Log lines are written to stderr with a local timestamp, level and account
scope, for example:

```
2026-12-25 01:02:03 [INFO] [Account 3] arrived at Pine Tree Field; gathering route reset
```

Pattern legs are not clipped to a field rectangle. Screen inspection is used
for the Pollen counter, speed-buff strip, cannon/hive prompts, and the
configured planter checks (nectar bars, inventory/planter templates, dialogs,
planter status images and the planter progress bar). Movement, full-backpack
reset/travel and planter actions remain driven by the configured options.

## Credits and license

Pattern routes and the field travel/respawn logic are adapted from
[Natro Macro](https://github.com/NatroTeam/NatroMacro), which is licensed under
GPL-3.0. See `NOTICE` for details. If you distribute a derived version of this
project, the GPL-3.0 obligations for the adapted logic apply.
