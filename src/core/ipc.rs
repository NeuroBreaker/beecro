use std::{
    io::{Read, Write},
    os::unix::net::UnixStream
};
use tokio::time::Duration;
use anyhow::{anyhow, Result};

pub const SWAY_SOCKETS: &str = "/tmp/sway-sockets.txt";

pub fn sway_cmd(stream: &mut UnixStream, cmd: &str) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();

    let payload = cmd.as_bytes();
    stream.write_all(b"i3-ipc")?;
    stream.write_all(&(payload.len() as u32).to_ne_bytes())?;
    stream.write_all(&0_u32.to_ne_bytes())?;
    stream.write_all(payload)?;
    stream.flush()?;

    let mut header = [0u8; 14];
    stream.read_exact(&mut header)?;
    let reply_len = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]) as usize;
    let mut reply = vec![0u8; reply_len];
    stream.read_exact(&mut reply)?;
    Ok(())
}

pub fn connect_ipc(socket: &str) -> Result<UnixStream> {
    UnixStream::connect(socket)
        .map_err(|err| anyhow!("Failed to connect to {socket}: {err}"))
}
