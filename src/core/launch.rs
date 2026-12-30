use anyhow::{Context, Result, anyhow};
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::{DirBuilderExt, FileTypeExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use tokio::time::{Duration, sleep, timeout};

use super::env::{runtime_dir, uid};
use super::ipc::{connect_ipc, focus_game, sway_cmd};

const SWAY_CONF: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/resources/sway.conf");

/// Serialize sway startup so the Wayland socket diff cannot see another
/// account's freshly created display.
static SPAWN_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn home_dir() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .context("HOME is not set")
}

fn account_profile(home: &Path, account: u32) -> PathBuf {
    home.join(format!("mocktail/accounts/account-{account}"))
}

/// Give every account its own XDG config/data/state/cache folders so multiple
/// Nightcap instances can be logged into different Roblox accounts.
fn prepare_profile(account: u32) -> Result<PathBuf> {
    let home = home_dir()?;
    let profile = account_profile(&home, account);
    for sub in [
        "config/mocktail",
        "data/mocktail",
        "state/mocktail",
        "cache/mocktail",
    ] {
        fs::create_dir_all(profile.join(sub))?;
    }

    let config = profile.join("config/mocktail/config.yaml");
    if !config.exists() {
        fs::write(&config, "auth:\n  use_libsecret: false\n")?;
    }

    let shared_payloads = home.join(".local/share/mocktail/payloads");
    let profile_payloads = profile.join("data/mocktail/payloads");
    if shared_payloads.is_dir() && !profile_payloads.exists() {
        let temporary = profile.join("data/mocktail/payloads.tmp");
        let _ = fs::remove_dir_all(&temporary);
        let status = Command::new("cp")
            .args(["-a", "--reflink=auto"])
            .arg(&shared_payloads)
            .arg(&temporary)
            .status()
            .context("could not run cp for mocktail payloads")?;
        if !status.success() {
            let _ = fs::remove_dir_all(&temporary);
            return Err(anyhow!("could not copy mocktail payloads: {status}"));
        }
        fs::rename(&temporary, &profile_payloads).context("could not install mocktail payloads")?;
    }
    Ok(profile)
}

/// The game runs in a bubblewrap sandbox with read-only system files, an empty
/// home except its own account profile, a private runtime directory and only
/// the nested compositor's Wayland socket. WebKit's own sandbox remains off
/// for Nightcap compatibility; the outer sandbox is the security boundary.
pub fn mocktail_cmd(account: u32) -> String {
    format!(
        concat!(
            r#"bwrap --ro-bind / / --dev-bind /dev /dev --ro-bind /sys /sys"#,
            r#" --proc /proc --unshare-pid --unshare-ipc --unshare-uts"#,
            r#" --tmpfs /tmp --tmpfs "$XDG_RUNTIME_DIR""#,
            r#" --bind "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY""#,
            r#" --tmpfs "$HOME" --dir "$HOME/mocktail" --dir "$HOME/mocktail/accounts""#,
            r#" --dir "$HOME/mocktail/accounts/account-{account}""#,
            r#" --bind "$HOME/mocktail/accounts/account-{account}" "$HOME/mocktail/accounts/account-{account}""#,
            r#" --setenv XDG_CONFIG_HOME "$HOME/mocktail/accounts/account-{account}/config""#,
            r#" --setenv XDG_DATA_HOME "$HOME/mocktail/accounts/account-{account}/data""#,
            r#" --setenv XDG_STATE_HOME "$HOME/mocktail/accounts/account-{account}/state""#,
            r#" --setenv XDG_CACHE_HOME "$HOME/mocktail/accounts/account-{account}/cache""#,
            r#" --setenv WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS 1"#,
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
        ),
        account = account
    )
}

fn state_dir() -> Result<PathBuf> {
    let dir = Path::new(&runtime_dir()?).join("beecro");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&dir)?;
    Ok(dir)
}

fn state_file(account: u32) -> Result<PathBuf> {
    Ok(state_dir()?.join(format!("sway-{account}.sock")))
}

fn display_file(account: u32) -> Result<PathBuf> {
    Ok(state_dir()?.join(format!("wayland-{account}.display")))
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

pub fn saved_socket(account: u32) -> Option<String> {
    read_state(&state_file(account).ok()?)
}

pub fn saved_display(account: u32) -> Option<String> {
    read_state(&display_file(account).ok()?)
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

/// Ask every nested Sway session started by Beecro to exit and drop its saved
/// state files, so the next Connect spawns a fresh compositor.
pub fn close_all_sways() -> Result<usize> {
    let dir = state_dir()?;
    let mut sockets = Vec::new();
    let mut state_files = Vec::new();
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with("sway-") && name.ends_with(".sock") {
            if let Some(socket) = read_state(&path) {
                sockets.push(socket);
            }
            state_files.push(path);
        } else if name.starts_with("wayland-") && name.ends_with(".display") {
            state_files.push(path);
        }
    }

    let mut closed = 0;
    for socket in sockets {
        if is_alive(&socket)
            && let Ok(mut stream) = connect_ipc(&socket)
        {
            let _ = sway_cmd(&mut stream, "exit");
            closed += 1;
        }
    }
    for path in state_files {
        let _ = fs::remove_file(path);
    }
    Ok(closed)
}

/// Make sure a nested Sway with the game is running and remember both its IPC
/// socket and its Wayland display name (the helper needs the latter).
pub async fn run_box(account: u32) -> Result<()> {
    let (socket, _display, spawned) = match (saved_socket(account), saved_display(account)) {
        (Some(socket), Some(display)) if is_alive(&socket) => (socket, display, false),
        _ => {
            let _ = fs::remove_file(state_file(account)?);
            let _ = fs::remove_file(display_file(account)?);
            let (socket, display) = spawn_sway(account).await?;
            (socket, display, true)
        }
    };

    if spawned || !game_running(&socket) {
        prepare_profile(account)?;
        let mut stream = connect_ipc(&socket)?;
        sway_cmd(&mut stream, &format!("exec {}", mocktail_cmd(account)))?;
        // Give the game a moment to map its window, then direct all virtual
        // input towards it.
        sleep(Duration::from_millis(600)).await;
        focus_game(&socket, account);
    }

    Ok(())
}

pub async fn spawn_sway(account: u32) -> Result<(String, String)> {
    let _guard = SPAWN_LOCK.lock().await;
    let runtime = runtime_dir()?;
    let uid = uid()?;
    let before = wayland_sockets()?;

    let mut sway = Command::new("sway")
        .arg("-c")
        .arg(SWAY_CONF)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("failed to launch sway")?;

    let pid = sway.id();
    let socket = format!("{runtime}/sway-ipc.{uid}.{pid}.sock");
    let socket_path = Path::new(&socket);

    let setup: Result<String> = async {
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
        match created.as_slice() {
            [display] => Ok((*display).clone()),
            _ => Err(anyhow!(
                "could not identify nested Sway Wayland socket (new sockets: {created:?})"
            )),
        }
    }
    .await;

    let display = match setup {
        Ok(display) => display,
        Err(error) => {
            let _ = sway.kill();
            let _ = sway.wait();
            return Err(error);
        }
    };

    let saved = state_file(account)
        .and_then(|path| save_state(&path, &socket))
        .and_then(|_| display_file(account))
        .and_then(|path| save_state(&path, &display));
    if let Err(error) = saved {
        let _ = sway.kill();
        let _ = sway.wait();
        return Err(error);
    }

    Ok((socket, display))
}

#[cfg(test)]
mod tests {
    use super::{account_profile, mocktail_cmd};
    use std::path::{Path, PathBuf};

    #[test]
    fn account_profile_paths_are_separate() {
        let home = Path::new("/home/user");
        assert_eq!(
            account_profile(home, 3),
            PathBuf::from("/home/user/mocktail/accounts/account-3")
        );
        let command = mocktail_cmd(3);
        assert!(command.contains("$HOME/mocktail/accounts/account-3/config"));
        assert!(command.contains("$HOME/mocktail/accounts/account-3/data"));
        assert!(command.contains("$HOME/mocktail/accounts/account-3/state"));
        assert!(command.contains("$HOME/mocktail/accounts/account-3/cache"));
        assert!(command.contains("--ro-bind / /"));
        assert!(!command.contains("--bind / /"));
        assert!(command.contains(r#"--tmpfs "$HOME""#));
        assert!(command.contains(r#"--bind "$HOME/mocktail/accounts/account-3""#));
        assert!(!command.contains(r#"--bind "$XDG_RUNTIME_DIR/pipewire-0""#));
        assert!(!command.contains(r#"--bind "$XDG_RUNTIME_DIR/bus""#));
    }
}
