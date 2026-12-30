# Beecro

Bee Swarm Simulator macro for Linux.

## Development stage

Beecro is **in active development** (version 0.1.0, pre-release alpha). There is
no packaged release or installer yet; build it from source. The main gathering
loop, field travel, planters, Boost, Collect/Kill and Status features are
implemented and ported from Natro Macro, but some tabs/features (Quests/Misc
placeholders and Natro's separate timer submacro) are not ported yet. Only
Linux Wayland setups have been tested, primarily Arch Linux with a 1920-wide
BSS HUD at Display Scale 100%.

## Dependencies

**Build-time:**

- Rust 1.85+ with Cargo (this project uses the Rust 2024 edition)
- `pkg-config`
- GTK4 development headers (`gtk4`)
- `libxkbcommon` and Wayland client development headers

**Runtime:**

- A Wayland session (the GUI is GTK4; input injection uses nested Sway)
- `sway` and `swaymsg`
- `bwrap` (bubblewrap)
- `mocktail` (the Nightcap/Roblox Linux client) available in `PATH`; its
  payloads are copied from `~/.local/share/mocktail/payloads/`
- `grim` and `tesseract` with the `eng` traineddata (OCR, cannon/hive prompts
  and HUD template checks)
- `curl` (Discord status webhook/bot delivery and Night Detection announcements)
- `pipewire`/PulseAudio and a session D-Bus (used by the sandboxed game)

All Rust crate dependencies are listed in `Cargo.toml` and locked in
`Cargo.lock`.

## Installation

There is no system-wide installer yet. Build and run from the repository:

```sh
# Arch Linux package names (use your distro's equivalents elsewhere)
sudo pacman -S --needed rust pkgconf gtk4 libxkbcommon wayland \
    sway bwrap grim tesseract tesseract-data-eng
# Install the Nightcap/mocktail client separately so `mocktail` is in PATH.

git clone https://github.com/NeuroBreaker/beecro.git
cd beecro
cargo build --release
./target/release/beecro
```

Because Beecro is a Roblox/Bee Swarm Simulator macro, you also need a working
Nightcap/mocktail installation and a Roblox account logged into the isolated
profile prepared by Beecro under `~/mocktail/accounts/account-<n>/`.

## Quick start

Run `./target/release/beecro`, press **Connect**, fill in the **Settings** and
**Gather** pages, then press **Start**. Multiple accounts have their own
**Account** page and isolated Nightcap profile. Full details, CLI usage and
feature descriptions are in [for-devs.md](HOW_IT_WORKS.md).

## Credits and license

Beecro is developed by [NeuroBreaker](https://github.com/NeuroBreaker/beecro).

Pattern routes and the field travel/respawn logic are adapted from
[Natro Macro](https://github.com/NatroTeam/NatroMacro), which is licensed under
GPL-3.0. See `NOTICE` for details. If you distribute a derived version of this
project, the GPL-3.0 obligations for the adapted logic apply.
