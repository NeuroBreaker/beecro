use std::{
    os::unix::fs::{FileTypeExt, DirBuilderExt},
    path::{Path, PathBuf},
    process::{Stdio, Command},
    io::Write, fs, 
};
use tokio::time::{Duration, sleep, timeout};
use anyhow::{Context, Result, anyhow};

use super::env::{runtime_dir, uid};
use super::ipc::{SWAY_SOCKETS, connect_ipc, sway_cmd};

const SWAY_CONF: &str = "./resources/sway.conf";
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

pub fn saved_socket() -> Option<String> {
    let s = fs::read_to_string(state_file().ok()?).ok()?;
    let s = s.trim();

    if s.is_empty() {
        None
    } else {
        Some(s.to_owned())
    }
}

fn save_socket(socket: &str) -> Result<()> {
    let path = state_file()?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, socket)?;
    fs::rename(tmp, path)?;
    Ok(())
}

fn is_alive(socket: &str) -> bool {
    if !fs::metadata(socket)
        .map(|m| m.file_type().is_socket())
        .unwrap_or(false)
    {
        return false;
    }

    Command::new("swaymsg")
        .args(["-s", socket, "-t", "get_version"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub async fn run_box() -> Result<()> {
    let (socket, spawned_by_us) = match saved_socket() {
        Some(sock) if is_alive(&sock) => (sock, false),
        Some(_) => {
            let _ = fs::remove_file(state_file()?);
            (spawn_sway().await?, true)
        }
        None => (spawn_sway().await?, true)
    };

    if spawned_by_us {
        save_socket(&socket)?;
        let mut stream = connect_ipc(&socket)?;
        let exec_command = format!("exec {MOCKTAIL_CMD}"); // --fps {fps} run {id}

        sway_cmd(&mut stream, &exec_command)?;
        // Keep all nested input directed at the game surface.
        let _ = Command::new("swaymsg")
            .args(["-s", &socket, "[app_id=\"mocktail\"]", "focus"])
            .status();
    }

    Ok(())
}

pub async fn spawn_sway() -> Result<String> {
    //if !super::env::has_bin("sway") {
    //    return Err(anyhow!("install sway for macro (arch linux: sudo pacman -S sway)"));
    //}

    let rt_dir = runtime_dir()?;
    let user_uid = uid()?;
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
    let socket = format!("{rt_dir}/sway-ipc.{user_uid}.{pid}.sock");
    let socket_path = Path::new(&socket);
    let wait_result = timeout(Duration::from_secs(5), async {
        loop {
            if let Some(status) = sway.try_wait()? {
                return Err(anyhow!("Sway failed to start: {}", status));
            }

            if socket_path.exists() {
                return Ok(());
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await;

    match wait_result {
        Ok(Ok(_)) => {}
        Ok(Err(e)) => {
            eprintln!("Sway error: {}", e)
        }
        Err(e) => eprintln!("{}", e),
    }

    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(SWAY_SOCKETS)?;
    writeln!(file, "{socket}")?;

    Ok(socket)
}
