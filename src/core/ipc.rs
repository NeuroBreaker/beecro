use std::{
    io::{Read, Write},
    os::unix::net::UnixStream
};
use swayipc_async::{Connection, Node};
use tokio::time::{Duration, sleep, timeout};
use anyhow::{anyhow, Result};
use super::launch::MOCKTAIL_CMD;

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

pub fn exec_in_sway(socket: &str, command: &str) -> Result<()> {
    std::process::Command::new("swaymsg")
        .args(["-s", socket, "exec", "--", "sh", "-c", command])
        .status()?.success().then_some(()).ok_or_else(|| anyhow!("nested sway rejected input command"))
}

//pub async fn game_window(ipc: &mut Connection) -> Result<Option<Node>> {
//    let mut tree = ipc.get_tree().await?;
//
//    Ok(tree.find_as_ref(|n| n.marks.iter().any(|m| m == "beecro-game")
//                        || n .app_id.as_deref() == Some("mocktail")))
//}
//
//pub async fn ensure_game(socket: &str) -> Result<()> {
//    let mut ipc = swayipc_async::Connection(socket).await?;
//
//    if game_window(&mut ipc).await?.is_some() {
//        return Ok(())
//    }
//
//    let outcomes = ipc.run_command(format!("exec {MOCKTAIL_CMD}")).await?;
//    ensure_ok(outcomes)?;
//
//    timeout(Duration::from_secs(10), async {
//        loop {
//            if game_window(&mut ipc) {
//                return Ok(());
//            }
//
//            sleep(Duration::from_millis(100).await)
//        }
//    }).await?;
//
//    Ok(())
//}
