# How Beecro works

Detailed behaviour, patterns, routes, planters, boosts and CLI reference.
See [README.md](README.md) for installation and quick start.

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
individual settings (three-row field rotation with its pattern options, Until
Mins/Pack%, To Hive By, Rotate Camera, Sprinkler location/distance and Drift
Comp, plus move method, hive bees, sprinkler type, hive slot, OCR options,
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
- **Kettle** — user pattern `Kettle.ahk` by Dully176 for Pine Tree: two fixed
  loops of straight and diagonal sweeps with its built-in camera turns and
  `digi` zoom-out stops. It keeps the script's `digi := true`, `loops := 2`,
  `l := 6` settings and ignores Size/Reps/Invert/Facing corner like the
  original.
- **Stationary** — repeats Natro Macro's 10-second `Sleep 10000` in place.

Each of the three **Field Rotation** rows on the Gather page exposes Natro
Macro's per-field options: **Field** (rows 2 and 3 may be **None**), **Pattern
shape**, **Size** (`XS` = 0.25, `S` = 0.5, `M` = 1, `L` = 1.5, `XL` = 2),
**Reps** (1–9), **Invert F/B**, **Invert L/R**, **Facing corner** (beecro's
Fork/e_lol option), **Rotate Camera** direction/turns (None/Left/Right, 1–4),
**Until Mins/Pack%**, **To Hive By** (Walk/Reset), **Sprinkler Location**
(Center, Upper Left, Upper, Upper Right, Right, Lower Right, Lower, Lower Left,
Left) and **Distance** (1–10), plus **Drift Comp**. The options match the
formulas in Natro's `patterns/*.ahk` and `nm_GoGather`; `Facing corner` adds
Fork's initial forward step and e_lol's longer diagonal step. Selecting a
**Field** applies Natro Macro's `FieldDefault` values for that field, or the
values saved with that row's **Save** button; **Reset** restores Natro's
built-in defaults for that field. **Copy**/**Paste** move a row through the
system clipboard. The default field is Sunflower (CornerXSnake, size M, 4 reps,
Invert L/R on); Clover, Stump and Cactus default to Stationary, size S, 1 rep.
Pattern legs are executed unconstrained in sequence from wherever the travel
route leaves the character, as in Natro Macro, without clipping or mirroring
them to a field rectangle.

On the **Settings** page enter your **Base BSS speed (studs/s)** — the BSS
Settings movement speed without temporary buffs (default 28) — your
**Roblox sensitivity** (`MouseSensitivity`, 1 = game default), **Hive slot**
(1–6), **Hive bees** (0–50), and the **Detect full backpack (OCR)** /
**OCR every (ms)** options. Higher
sensitivity shortens the camera-key hold used for route turns proportionally,
so the same `Comma`/`Period` rotation lands at the same angle. Every 200 ms the
helper reads the buff bar with `grim` and applies Natro Macro's speed
correction to Haste stacks, Coconut Haste, Bear Morph, Haste+, Oil and Super
Smoothie, so walking time adapts when buffs appear or expire. Fork and SuperCat
use Natro's `Walk` haste caps (99 for Fork's straight strokes and 10 for
SuperCat's forward/back strokes), so Haste does not speed those capped legs.
After placing the sprinkler at the row's **Sprinkler Location** and
**Distance**, the helper applies the row's **Rotate Camera** direction and
turns. When **Drift Comp** is enabled, after every full pattern cycle it runs
Natro's field drift compensation, locating the Supreme saturator's neon-blue
marker and walking back toward it when it leaves the central camera box. The
buff-bar and drift detection expect a 1920-wide BSS HUD (Display Scale 100%)
and Shift Lock off.

The left mouse button is held while gathering.

## Field selection and travel routes

Select the farm **Field** rows and **Move method** on the Gather page. Beecro
uses Natro Macro's `paths/gtf-*.ahk` routes adapted to distance-based movement
and live speed:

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

**To Hive By** selects what happens when a field session ends (backpack full,
**Pack%**, or **Until Mins**): **Walk** (default, Natro Macro's
`FieldReturnType`) follows Natro's `paths/wf-*.ahk` route on foot back to the
hive, while **Reset** respawns there directly. The `wf` routes include the same
portal, glider, yellow-cannon, `HiveBees` (Stump/Pineapple below 12 bees, Pine
Tree below 25 bees) and `MoveMethod` branches as Natro; before walking back the
helper undoes the field camera rotation, matching Natro's gather exit. After
converting at the hive, the helper advances to the next non-**None** Field
Rotation row (1 → 2 → 3 → 1), travels there and uses that row's pattern,
sprinkler, camera rotation, pack/time limits and return method.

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

The main window mirrors Natro Macro's tab layout: **Gather**, **Collect/Kill**
(with Collect/Kill sub-tabs), **Boost**, **Quests**, **Planters**, **Status**,
**Settings**, **Misc** and **Credits**. The Boost tab is ported as described
above (including the Sticker printer controls in its Stickers group), the
**Collect/Kill** tab ports Natro's Collect and Kill sub-tabs (see below), and
the **Status** tab ports Natro's Status Log, Total/Session statistics and
Discord Integration settings. The remaining not-yet-ported Quests/Misc tabs
are present as placeholders so the structure matches Natro while the remaining
features are ported.

Blender slots are configured on **Collect/Kill → Collect**, and Wind Shrine
slots on **Boost**, exactly as in Natro Macro. **Planters** has the **Show
Timers (F5)** button, which toggles Natro's separate timer window (also
available with **F5** for the active account). The timer window shows the
remaining time/status of the three planter slots, the three Blender slots and
the two Wind Shrine slots, plus placeholders for Natro's monster timers and
honey stats. Planter rows provide **Ready**, **-1HR**, **+1HR** and
**Add/Clear**; Blender/Shrine rows provide **Ready**, **-1**, **+1** and
**Add/Clear** with Natro's item, amount and finite/infinite repeat dialog.
Planter state is stored per account under
`$XDG_CONFIG_HOME/beecro/planters-<account>.state` (or
`~/.config/beecro/planters-<account>.state`) and Blender/Shrine state under
`$XDG_CONFIG_HOME/beecro/blender_shrine-<account>.state` (or
`~/.config/beecro/blender_shrine-<account>.state`), so the timer UI and the
live helper see the same values. When the helper reaches a pattern cycle
boundary it checks due Blender and Wind Shrine timers, travels with Natro's
`gtc-blender`/`gtc-WindShrine` routes, and performs the same Blender
crafting/donation interaction and Shrine loot sweep as Natro before returning
to the gather field. Natro's separate timer submacro details for monsters, status
and the other collect tasks are outside this slice.

## Boosts

The **Boost** page ports Natro Macro's Boost tab:

- **Field Boost** — three cyclic booster slots (`None`, `Blue`, `Red`,
  `Mountain`); each color can only be selected once and choosing `None` in an
  earlier slot disables and clears the later slots, exactly like
  `nm_FieldBooster`. **Separate By** sets the minimum separation in minutes
  between booster trips (0–60 in five-minute steps, default 15). **Gather in
  Boosted Field** enables Natro's Boost Chaser: before each gather cycle the
  helper scans the top boost strip for a boosted field in Natro's order
  (Blue, Mountain Top, Red, Coconut, then Mountain Top) and gathers there with
  that field's saved/built-in `FieldDefault` settings. **Select Boosted Gather
  Fields** opens the 16-checkbox dialog (Blue, Mountain top, Coconut and Red
  groups; default all checked except Coconut). Enabling Coconut while Boost
  Chaser is on automatically enables **Coconut** on the Collect tab's
  Dispensers section and shows Natro's notice — the Coconut dispenser then
  travels on its four-hour cooldown when Boost Chaser is not handling it.
- **Hotbar Slots** — slots 2–7 each have Natro's condition list (`Never`,
  `Always`, `At Hive`, `Gathering`, `Attacking`, `Microconverter`,
  `Whirligig`, `Enzymes`, `GatherStart`, `Snowflake`), a per-slot interval in
  seconds (1–99999, default 900), and for `Snowflake` an "Until" buff-percent
  threshold (1–100). `Always`/`At Hive`/`Gathering`/`GatherStart`/`Snowflake`
  press the slot key on their schedule; `GatherStart` adds Natro's extra 10 s
  offset when its interval is 10 s or less. `Microconverter` is used instead
  of returning to the hive while the backpack is full (30 s cooldown),
  `Whirligig` tries Natro's hotbar whirligig return at the end of a field
  session, and `Snowflake` checks the top-strip science/snowflake icons and
  only uses the slot while the detected Snowflake amount is below the
  configured maximum. `LastHotkey`, `LastMicroConverter`, `LastWhirligig` and
  the remaining Natro timestamps persist in the account settings.
- **Auto Field Boost** — the button opens Natro's dialog.
  Activating asks for Natro's warning and resets `AFBdiceUsed` /
  `AFBglitterUsed`, turns off Boost Chaser (the two features are mutually
  exclusive), and starts the hours counter; cancelling leaves it off.
  Re-buff interval choices are 8–15 minutes in 0.5-minute steps (default
  12.5). Dice, Glitter and Free Field Boosters can be enabled independently,
  with Dice/Glitter hotbar slots 2–7; the helper uses the free field booster
  first, rerolls Dice until the field is boosted, alternates Dice/Glitter to
  stack `FieldBoostStacks`, and tracks `FieldLastBoosted`,
  `FieldLastBoostedBy` and `FieldNextBoostedBy`. Deactivation limits can cap
  Dice uses, Glitter uses and elapsed hours; Reset Used buttons zero the
  counters, and hitting a limit disables the corresponding item/feature just
  as in Natro. Every help button has Natro's explanation text.
- **Stickers** — **Sticker Stack** uses `Tickets` (default), `Sticker` or
  `Sticker+Tickets` with Natro's confirmation when switching away from
  Tickets, a timer mode of **Detect** (reads the stack boost timer from the
  dialog with the Natro pixel templates, default) or a custom timer
  (900–86400 s), and Hive/Cub/Voucher skin confirmations. At the Sticker Stack
  it detects the timer, selects a Sticker/Skin/Voucher or Tickets, handles
  Natro's Yes/No prompts (including the too-many-prompts and no-tickets
  errors) and disables itself when no items remain. **Sticker Printer**
  selects a Basic/Silver/Gold/Diamond/Mythic egg and collects on Natro's
  one-hour cooldown, detects the cooldown message, handles the confirm/Yes
  prompts, disables itself when no eggs remain, and waits for the print.
- **Wind Shrine** — the existing two-slot Natro donation workflow described
  below.

Sticker Stack/Printer actions run from the collect boundary like Natro's
`nm_Collect`/`nm_Boost`, and booster trips/re-buff checks run while gathering.
The optional `boost_settings` helper/control token carries all of these
settings, counters and timestamps, so a running helper and the GUI share the
same per-account state. HUD templates for the boost strip, Sticker Stack
digits/icons, Sticker Printer CD/confirm markers, buff digits, Snowflake icon,
Whirligig icon and science buff are embedded from Natro's `nm_image_assets`.

## Collect / Kill

The **Collect/Kill** page ports Natro Macro's Collect and Kill sub-tabs and
their runtime actions on the existing pattern-cycle collect boundary.

**Collect** includes Wealth Clock (with the Stockings chain when Beesmas is
active), Mondo (Buff/Kill/Tag/Guid with loot direction and Buff seconds),
Ant Pass (Pass/Challenge, Use Tickets, pass-full/cooldown/none templates),
Robo Pass, Honeystorm, Memory Match (Normal/Night/Mega/Extreme/Winter with the
Options dialog for Allow Gather Interrupt and per-item/per-game ignore
settings), Dispensers (Honey, Treat, Blueberry, Strawberry, Coconut, Royal
Jelly, Glue with the inventory gumdrop drag, and Robo Pass), the Beesmas group
(Allow Gather Interrupt, Stockings, Honey Wreath, Feast, Robo Party De-level,
Gingerbread, Snow Machine, Candles, Winter Memory Match, Samovar, Lid Art,
Gummy Beacon), and Blender. Each task uses Natro's cooldown, routes
(`paths/gtc-*.ahk`), E-button check, post-collect loot sweep and failure retry
behaviour. Memory Match uses OfficerAC's digit/icon templates, 5x4/4x4 grid,
chance detection, tile screenshot comparison and the configured ignore lists.
The Beesmas group uses the manual Enable/Disable switch because Natro's
GitHub Beesmas-date fetch is not part of this port.

**Kill** includes Bug Run (Select All, Monster Respawn Time percentage,
Allow Gather Interrupt, and Loot/Kill checks for Ladybugs, Rhino Beetles,
Spider, Mantis, Scorpions and Werewolf), Stingers (Kill Vicious Bee, Only
Daily Bonus and the six low-bee-warned fields), and Bosses (King Beetle,
Tunnel Bear with Baby Love, Coco Crab warning, Stump Snail with Shell amulet
mode, HP and 5/10/15/Kill time, Commando with level, HP and
5/10/15/Kill time). Kill uses the Natro health-bar color detector
(`0xff1fe744` / `0xff6b131a`), active-honey pixel check, amulet prompt
detection, boss/monster cooldown scaling by Monster Respawn Time, night
detection with `confirm_night` templates, Vicious Bee chat checks, Mondo
buff/kill cycles (from Mountain Top planter route), Bug Run path and attack
patterns, and Natro's boss attack/timer/loot sequences.

Collect/Kill settings, counters and timestamps are stored in the account
settings file under the `collect` key and passed to the helper as the final
optional `collect_settings` token. The pages' **Coconut** dispenser checkbox
shares Natro's Collect/Boost behavior with Boost Chaser (enabling it from
Boost Chaser enables the Collect checkbox, and Boost Chaser handles the
Coconut trip while active).

## Status

The **Status** page mirrors Natro Macro's Status tab: a 15-line **Status Log**
with the **Reverse Order** toggle, a **Stats** group with **Total** and
**Session** columns plus the **Reset** button (resets Total, like
`nm_ResetTotalStats`), and a **Discord Integration** group with **Change
Discord Settings**. The log starts at `Startup: UI` and records Natro-style
`State: Objective` entries for GUI actions, helper Start/Pause/Stop, field
arrival/end, backpack conversion, Boost/Collect/Kill actions, planters, Vicious
Bee/Boss/Bug kills and night detection. Status log lines are shared through
`$XDG_RUNTIME_DIR/beecro/status-<account>.log` while the Statistics live in the
account settings `[Status]`/`status` token. Statistics follow Natro's durations
(`hh:mm:ss`), session reset on Start (including Start after Stop), active
runtime/gather/convert accounting, and ViciousKills/BossKills/BugKills/
PlantersCollected counters; QuestsComplete and Disconnects stay at `0` until
those features exist.

**Change Discord Settings** opens Natro's webhook/bot settings: Webhook URL or
Bot Token, Main/Report channel IDs and command User ID in Bot mode, screenshot
filters (Critical, Amulet, Machine, Balloon, Vicious Bee, Death, Planter, Honey,
Honey Update, Debugging), ping filters (Critical Error, Disconnect, Game
Frozen, Phantom, Unexpected Death, Emergency Balloon) and the **Night Detection
Announcement** dialog (Enabled, Name, Ping ID, Webhook and an optional Server
Link used for the announcement URL). Status messages are sent through `curl`
with Natro's embed colors, message escaping, screenshot attachments and ping
conditions; Bot mode posts to the configured channels but does not poll
Discord for chat commands yet. Night announcements are posted to their own
webhook with the embedded Natro moon icon when `Detected: Night` is emitted.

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

On the **Settings** page, **Detect full backpack (OCR)** enables the check and
**OCR every (ms)** controls how often the screen is read; **Hive slot** (1–6)
tells the travel route which hive slot belongs to the character. On the Gather
page each row's **Pack%** is the fill level that triggers the field change. A
higher **Pack%** triggers later (100
means literally full). Each row's **Until Mins** is also a time limit: when it
expires the helper ends the field session the same way as a full backpack.
OCR runs in a background thread so it never blocks or changes the timing of
movement keys.

When the backpack reaches the threshold or the time limit expires, the helper:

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
   the ramp, then follows the next Field Rotation row's Natro route (Cannon
   branch when **Move method** is Cannon, walking branch when it is Walk, or
   the field's walking-only path where Natro has no Cannon branch);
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
   (without temporary buffs), Roblox sensitivity, **Hive slot**, **Hive bees**
   and OCR options. On the Gather page fill the three **Field Rotation** rows
   (field, pattern shape/size/reps/invert, Until Mins/Pack%, To Hive By, Rotate
   Camera, Sprinkler Location/Distance, Drift Comp; slots 2–3 may be None) and
   choose **Move method** and **Sprinkler type**. Configure
   Blender and the Collect/Kill options on **Collect/Kill**, and the Boost-tab
   Boosters, Hotbar Slots, Auto Field Boost, Stickers and Wind Shrine on
   **Boost** (enable the Collect tab's **Coconut** option if you want the
   Coconut dispenser without Boost Chaser, or let Boost Chaser enable it for
   you). On the
   **Planters** page choose Off/Automatic/Manual, configure priorities, allowed
   planters/fields and manual cycles. Use **Show Timers (F5)** for the
   planter/Blender/Wind Shrine timer window. Keys follow one another without any
   idle delay.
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
       [planter_settings] [rotation] [field_defaults] [current_slot] \
       [boost_settings] [collect_settings] [status_settings]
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
are `Walk` (default) and `Reset`; the optional comma-separated
`planter_settings` token is the encoded planter configuration written by the
**Planters** page (omitted means planter mode Off with Natro's defaults); the
final optional `rotation`, `field_defaults`, `current_slot`,
`boost_settings`, `collect_settings` and `status_settings` tokens are the
encoded three-row Gather rotation, saved per-field defaults, active rotation
row, Boost-tab settings/counters, Collect/Kill settings/counters and Status-tab
statistics/Discord settings written by the **Gather**, **Boost**,
**Collect/Kill** and **Status** pages (omitted means one row built from the
fields above and Natro's Boost/Collect/Status defaults).

Log lines are written to stderr with a local timestamp, level and account
scope, for example:

```
2026-12-25 01:02:03 [INFO] [Account 3] arrived at Pine Tree Field; gathering route reset
```

Pattern legs are not clipped to a field rectangle. Screen inspection is used
for the Pollen counter, speed-buff strip, cannon/hive prompts, boost strip
templates/colors, Sticker Stack timer and sticker icons, Sticker Printer
cooldown/confirm markers, Snowflake/science buffs, Whirligig icon, Collect/Kill
pass/amulet/night/Memory Match/Vicious Bee/Mondo/boss templates and health
bars, and the configured planter checks (nectar bars, inventory/planter templates, dialogs,
planter status images and the planter progress bar). Movement, full-backpack
reset/travel and planter actions remain driven by the configured options. The
Natro balloon conversion workflow (where the `Enzymes` hotbar key acts) is not
part of beecro's conversion yet; the Enzymes slot is stored in the Boost
config for compatibility.

