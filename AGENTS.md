# AGENTS.md

## Project map
- Single Rust 2024 binary. `src/main.rs` dispatches `--gather ...` to the headless helper (`core::gather::run`); otherwise it starts the GTK4 app (`ui::app`).
- Core modules: `config.rs` settings/CLI/control-file format, `wayland.rs` virtual input, `patterns.rs` + `navigate.rs` field patterns, `route.rs` route data (`gtf`/`gtp`/`wf`/`gtc` and Kill routes), `buffs.rs` buff detection/speed formula, `ocr.rs` screen capture/Pollen OCR/template registry, `gather.rs` helper state machine and signal handling. Feature logic: `planter_actions.rs`/`planters.rs`, `boost_actions.rs`/`boost.rs`, `collect_actions.rs`/`collect.rs`, `blender_shrine.rs`.
- UI: `ui/pages/gather.rs` main control page, `ui/pages/collect.rs` Collect/Kill page (including Blender), `ui/pages/boost.rs` Boost page (including Wind Shrine and Stickers), `ui/pages/planters.rs`, `ui/pages/settings.rs`, `ui/pages/timers.rs`; Quests/Status/Misc are placeholders in `ui/app.rs`.
- Nested game launch is in `core/launch.rs` (`sway -c resources/sway.conf` + `bwrap ... mocktail`); state files live in `$XDG_RUNTIME_DIR/beecro/`.

## Commands
- Build: `cargo build --release`
- Test: `cargo test` (focused: `cargo test <name>`)
- Lint: `cargo clippy --all-targets`
- Format only changed files: `rustfmt --edition 2024 <files>`. Avoid `cargo fmt --all` for small changes: it reformats unrelated files in this repo.
- Runtime tools needed for full behavior: `sway`, `swaymsg`, `bwrap`, `mocktail`, `grim`, `tesseract` with `eng` traineddata.

## Non-obvious invariants
- **Never kill/recreate the gather helper on Pause/Stop/Start.** One helper lives until app exit; Pause/Stop/Start are signals: `SIGUSR1` pause, `SIGHUP` stop+reset, `SIGUSR2` start/resume, `SIGTERM`/`SIGINT` exit. New settings are written to `$XDG_RUNTIME_DIR/beecro/gather-<pid>.conf` before `SIGUSR2`. Recreating the virtual keyboard makes Sway reinstall the keymap in Nightcap and can SIGSEGV it.
- Start after Stop (and the initial Start) runs `Esc → R → Enter` respawn, conversion at the hive, then the Natro route for the selected field (`route::respawn_to_field`) before the pattern starts. BSS respawns directly at the player's own hive — do not add a spawn-to-hive walk. Pause resumes in place; Pause during the transition restarts the transition from respawn on next Start.
- Movement is distance-based in tiles (1 tile = 4 studs), not fixed key-hold time. `SpeedMonitor` samples the top-left buff strip every 200 ms via `grim`; `walk_tiles`/`wait_tiles` integrate the current speed. Base speed (BSS speed without temporary buffs, default `config::DEFAULT_BASE_SPEED`) is entered on the Settings page and shared with the Gather page via a per-account `Rc<Cell<f64>>` in `ui/app.rs`. Speed formula and accepted buffs follow Natro Macro `Walk.ahk`.
- Multiple accounts live in `ui/app.rs` (account selector + per-account stacks); each has its own nested Sway/display state files (`sway-<n>.sock`, `wayland-<n>.display`), helper and Nightcap profile under `~/mocktail/accounts/account-<n>/` (isolated `XDG_*` dirs).
- Adding a config field touches all of: `GatherConfig::new`, CLI parsing (`from_helper_values`), `cli_args`, `control_line`/`apply_control`, `load_settings_file`/`save_settings_file`, runtime merge (`save_settings`/`save_settings_runtime`/`merge_disk_boost_runtime`), config tests, and the UI wiring in `ui/app.rs` + both pages. Keep the positional CLI/control-file field order and README docs in sync. Current tail order after `--gather`: `... [boost_settings] [collect_settings]` (values indices 23 and 24); control line tail: `... boost collect` (token indices 21 and 22).
- Collect/Kill runtime follows Natro's priority order: Night/Mondo, Bug Run, Collect tasks (Clock, Blender, Ant, RoboPass, dispensers, Beesmas, Memory Match, Honeystorm, HoneyLB, Sticker Printer), then Boost items (Sticker Stack, Wind Shrine). Collect settings/timestamps use the `collect` token; Coconut remains in `BoostConfig` because Natro's Boost Chaser shares it with the Collect checkbox. Beesmas active state is a manual UI toggle (no GitHub date fetch). Keep Blender/Wind Shrine state on disk (`blender_shrine.rs`) and Sticker/Coconut behavior compatible with the existing Boost page.
- New image templates live under `resources/images/<group>/` and must be registered in `ocr.rs::template_png` plus the template test; Collect/Kill/Memory Match/night/kill templates are embedded from Natro's `nm_image_assets`.
- Wayland keycodes: wire value is evdev = XKB keycode − 8. Adding a non-movement key requires updating `TapKey`, `Keycodes`, `standard_keymap` and its keycode test in `core/wayland.rs` (includes `Slash` for Vicious Bee chat).
- HUD calibration: Pollen crop fractions and cannon template in `ocr.rs`, and buff strip geometry (`BUFF_STRIP_TOP = 69`, Natro pixel templates) in `buffs.rs`, are calibrated for a 1920-wide BSS HUD at Display Scale 100%; shift lock must be off and the camera uses the default post-respawn direction. Re-check against a real screenshot if HUD/layout or resolution changes.
- Adapted from Natro Macro (GPL-3.0) in `patterns.rs`, `route.rs`, `gather.rs`, `buffs.rs`, `planter*.rs`, `boost*.rs`, `collect*.rs`, `blender_shrine.rs`, Collect/Kill UI, and embedded templates in `ocr.rs`/`resources/images`. Keep `NOTICE` attribution updated when changing that logic.

## Testing limits
- Unit tests are pure and cover config round-trips (including `collect`), pattern bounds, OCR parsing/preprocessing and template registration, buff formula/synthetic digit, Collect config/cooldown/interrupt formulas, health-bar colour detection, route data and XKB keycodes. They do not exercise real Wayland input, `grim`/`tesseract`, template matching against the live HUD, or the game; verify route/OCR/template/buff/input and Collect/Kill changes in a real nested game session.

## Collaboration
- The user is available to help and explicitly asked to always be consulted: ask questions or request logs/screenshots/game checks whenever local, game or environment knowledge is needed instead of guessing.
