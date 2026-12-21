# Beecro
Bee Swarm Simulator macro for linux

## Status
pre-alpha. The Gather page now provides a basic movement loop that sends short
`W` plus alternating `A`/`D` inputs through `wtype`.

## Basic gather

Install `wtype` and run Beecro inside a Wayland session. Open the **Gather**
page, start the game window with **Connect**, then press **Start**. **Pause**
stops the current loop so it can be started again, while **Stop** ends it and
sets the status back to `Stopped`. This is intentionally a deterministic input
loop. It does not inspect the game screen or make AI decisions yet.
