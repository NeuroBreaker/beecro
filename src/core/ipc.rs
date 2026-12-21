use std::{
    io::{Read, Write},
    os::unix::net::UnixStream,
    process::Command,
};
use anyhow::{Result, anyhow};
use tokio::time::Duration;

pub const SWAY_SOCKETS: &str = "/tmp/sway-sockets.txt";

/// Send a raw i3/Sway IPC command and read the reply.
pub fn sway_cmd(stream: &mut UnixStream, command: &str) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();

    let payload = command.as_bytes();
    stream.write_all(b"i3-ipc")?;
    stream.write_all(&(payload.len() as u32).to_ne_bytes())?;
    stream.write_all(&0_u32.to_ne_bytes())?;
    stream.write_all(payload)?;
    stream.flush()?;

    let mut header = [0u8; 14];
    stream.read_exact(&mut header)?;
    let reply_length = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
    let mut reply = vec![0u8; reply_length];
    stream.read_exact(&mut reply)?;
    Ok(())
}

pub fn connect_ipc(socket: &str) -> Result<UnixStream> {
    UnixStream::connect(socket)
        .map_err(|error| anyhow!("failed to connect to {socket}: {error}"))
}

/// Focus the game window inside the nested compositor so virtual input lands
/// on it instead of on another window of the nested session.
pub fn focus_game(socket: &str) {
    let status = Command::new("swaymsg")
        .args(["-s", socket, r#"[app_id="mocktail"]"#, "focus"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if let Err(error) = status {
        eprintln!("could not focus the game window: {error}");
    }
}
