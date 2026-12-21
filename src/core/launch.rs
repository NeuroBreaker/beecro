use std::{
    collections::HashSet,
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, FileTypeExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use anyhow::{Context, Result, anyhow};
use tokio::time::{Duration, sleep, timeout};

use super::env::{runtime_dir, uid};
use super::ipc::{SWAY_SOCKETS, connect_ipc, focus_game, sway_cmd};

const SWAY_CONF: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/sway.conf");

/// The game is launched in a bubblewrap sandbox so it cannot touch the real
/// session, but it shares the nested compositor's Wayland socket.
pub const MOCKTAIL_CMD: &str = concat!(
    r#"bwrap --bind / / --dev-bind /dev /dev --ro-bind /sys /sys"#,
    r#" --bind /run /run --proc /proc --unshare-pid"#,
    r#" --tmpfs /tmp --tmpfs "$XDG_RUNTIME_DIR""#,

    r#" --dir "$XDG_RUNTIME_DIR/pulse""#,
    r#" --bind "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY""#,
    r#" --bind "$XDG_RUNTIME_DIR/pipewire-0" "$XDG_RUNTIME_DIR/pipewire-0""#,
    r#" --bind "$XDG_RUNTIME_DIR/pulse/native" "$XDG_RUNTIME_DIR/pulse/native""#,
    r#" --bind "$XDG_RUNTIME_DIR/bus" "$XDG_RUNTIME_DIR/bus""#,

    r#" --setenv SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS 0"#,
    r#" --setenv MOCKTAIL_ENGINE_PUMP_REST sleep"#,
    r#" --setenv MOCKTAIL_SMALL_TEXTURE_UPSCALE 1"#,
    r#" --setenv MOCKTAIL_ETC2_ENCODE_BUDGET 0"#,
    r#" --setenv MALLOC_ARENA_MAX 2"#,
    r#" --setenv PIPEWIRE_REMOTE pipewire-0"#,
    r#" --setenv PULSE_SERVER unix:"$XDG_RUNTIME_DIR/pulse/native""#,
    r#" --setenv DBUS_SESSION_BUS_ADDRESS unix:path="$XDG_RUNTIME_DIR/bus""#,
    r#" --setenv SDL_VIDEODRIVER wayland --setenv GDK_BACKEND wayland"#,

    r#" mocktail"#,
);

fn state_dir() -> Result<PathBuf> {
    let dir = Path::new(&runtime_dir()?).join("beecro");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)?;
    Ok(dir)
}

fn state_file() -> Result<PathBuf> {
    Ok(state_dir()?.join("sway.sock"))
}

fn display_file() -> Result<PathBuf> {
    Ok(state_dir()?.join("wayland.display"))
}

fn read_state(path: &Path) -> Option<String> {
    let value = fs::read_to_string(path).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn save_state(path: &Path, value: &str) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, value)?;
    fs::rename(temporary, path)?;
    Ok(())
}

pub fn saved_socket() -> Option<String> {
    read_state(&state_file().ok()?)
}

pub fn saved_display() -> Option<String> {
    read_state(&display_file().ok()?)
}

fn is_alive(socket: &str) -> bool {
    if !fs::metadata(socket)
        .map(|metadata| metadata.file_type().is_socket())
        .unwrap_or(false)
    {
        return false;
    }

    Command::new("swaymsg")
        .args(["-s", socket, "-t", "get_version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

fn game_running(socket: &str) -> bool {
    Command::new("swaymsg")
        .args(["-s", socket, "-t", "get_tree"])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).contains("mocktail"))
        .unwrap_or(false)
}

fn wayland_sockets() -> Result<HashSet<String>> {
    let mut sockets = HashSet::new();
    for entry in fs::read_dir(runtime_dir()?)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("wayland-")
            && entry
                .file_type()
                .map(|kind| kind.is_socket())
                .unwrap_or(false)
        {
            sockets.insert(name);
        }
    }
    Ok(sockets)
}

/// Make sure a nested Sway with the game is running and remember both its IPC
/// socket and its Wayland display name (the helper needs the latter).
pub async fn run_box() -> Result<()> {
    let (socket, _display, spawned) = match (saved_socket(), saved_display()) {
        (Some(socket), Some(display)) if is_alive(&socket) => (socket, display, false),
        _ => {
            let _ = fs::remove_file(state_file()?);
            let _ = fs::remove_file(display_file()?);
            let (socket, display) = spawn_sway().await?;
            (socket, display, true)
        }
    };

    if spawned || !game_running(&socket) {
        let mut stream = connect_ipc(&socket)?;
        sway_cmd(&mut stream, &format!("exec {MOCKTAIL_CMD}"))?;
        // Give the game a moment to map its window, then direct all virtual
        // input towards it.
        sleep(Duration::from_millis(600)).await;
        focus_game(&socket);
    }

    Ok(())
}

pub async fn spawn_sway() -> Result<(String, String)> {
    let before = wayland_sockets()?;
    let _ = fs::remove_file(SWAY_SOCKETS);

    let mut sway = Command::new("sway")
        .arg("-c")
        .arg(SWAY_CONF)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("failed to launch sway")?;

    let pid = sway.id();
    let socket = format!(
        "{}/sway-ipc.{}.{}.sock",
        runtime_dir()?,
        uid()?,
        pid
    );
    let socket_path = Path::new(&socket);

    timeout(Duration::from_secs(5), async {
        loop {
            if let Some(status) = sway.try_wait()? {
                return Err(anyhow!("Sway failed to start: {status}"));
            }
            if socket_path.exists() {
                return Ok(());
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .context("timed out waiting for Sway")??;

    // wlroots chooses the first free wayland-N name. Diffing the runtime
    // directory tells us exactly which display this Sway instance owns.
    let after = wayland_sockets()?;
    let created: Vec<&String> = after.difference(&before).collect();
    let display = created
        .first()
        .cloned()
        .cloned()
        .or_else(|| after.iter().next().cloned())
        .context("nested Sway did not create a Wayland socket")?;

    save_state(&state_file()?, &socket)?;
    save_state(&display_file()?, &display)?;

    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(SWAY_SOCKETS)?;
    writeln!(file, "{socket}")?;

    Ok((socket, display))
}
