use std::process::Stdio;
use std::{env, fs, os::unix::fs::MetadataExt};
use tokio::process::{Child, Command};
use anyhow::{Context, Result, anyhow};

const SWAY_CONF: &str = "./resources/sway.conf";

pub fn runtime_dir() -> Result<String> {
    if let Ok(val) = env::var("XDG_RUNTIME_DIR") {
        return Ok(val);
    }
    Err(anyhow!("XDG_RUNTIME_DIR not found"))
}

pub fn uid() -> Result<u32> {
    Ok(fs::metadata("/proc/self")?.uid())
}

pub fn run_box() -> Result<String> {
    let rt_dir = runtime_dir()?;
    let user_uid = uid()?;

    let child = Command::new("sway")
        .arg("-c")
        .arg(SWAY_CONF)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::inherit())
        .kill_on_drop(true)
        .spawn()?;

    let socket = format!("{rt_dir}/sway-ipc.{user_uid}.{}.sock", child.id().unwrap());

    spawn_mocktail().context("Не удалось запустить mocktail");

    Ok(socket)
}

// or nightcap
pub fn spawn_mocktail() -> Result<Child> {
    let rt_dir = runtime_dir()?;
    let display = env::var("WAYLAND_DISPLAY")?;
    let wayland_socket = format!("{rt_dir}/{display}");

    let cmd = Command::new("bwrap").args([
        "--bind",
        "/",
        "/",
        "--dev-bind",
        "/dev",
        "/dev",
        "--ro-bind",
        "/sys",
        "/sys",
        "--bind",
        "/run",
        "/run",
        "--proc",
        "/proc",
        "--unshare-pid",
        "--tmpfs",
        "/tmp",
        "--tmpfs",
        &rt_dir,
        "--setenv",
        "SDL_VIDEO_MINIMIZE_ON_FOCUS_LOSS",
        "0",
        "--setenv",
        "MOCKTAIL_ENGINE_PUMP_REST",
        "sleep",
        "--setenv",
        "MOCKTAIL_SMALL_TEXTURE_UPSCALE",
        "1",
        "--setenv",
        "MOCKTAIL_ETC2_ENCODE_BUDGET",
        "0",
        "--setenv",
        "MALLOC_ARENA_MAX",
        "2",
        "--bind", &wayland_socket, &wayland_socket,
        "--setenv", "SDL_VIDEODRIVER", "wayland",
        "--setenv", "GDK_BACKEND", "wayland",
        "dbus-run-session",
        "--",
        "mocktail",
    ]).spawn()?;

    Ok(cmd)
}
