use anyhow::{anyhow, Result};
use wayland_client::{globals::{registry_queue_init, GlobalListContents}, Connection, Dispatch, Proxy, QueueHandle};
use wayland_client::protocol::{wl_registry, wl_seat::WlSeat, wl_pointer::ButtonState};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};

#[derive(Default)] struct State { manager: Option<ZwlrVirtualPointerManagerV1>, seat: Option<WlSeat> }
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State { fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for State { fn event(_: &mut Self, _: &ZwlrVirtualPointerManagerV1, _: <ZwlrVirtualPointerManagerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<ZwlrVirtualPointerV1, ()> for State { fn event(_: &mut Self, _: &ZwlrVirtualPointerV1, _: <ZwlrVirtualPointerV1 as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }
impl Dispatch<WlSeat, ()> for State { fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {} }

pub fn left_hold(duration_ms: u64) -> Result<()> {
    let conn = Connection::connect_to_env().map_err(|e| anyhow!(e.to_string()))?;
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| anyhow!(e.to_string()))?;
    let qh = queue.handle();
    let manager = globals.bind::<ZwlrVirtualPointerManagerV1, _, _>(&qh, 1..=2, ()).map_err(|e| anyhow!(e.to_string()))?;
    let pointer = manager.create_virtual_pointer(None, &qh, ());
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
        .as_millis().min(u32::MAX as u128) as u32;
    // The nested Sway instance is intentionally fixed to a 1920x1080 canvas
    // by the launcher. Keep the pointer in its centre before clicking.
    pointer.motion_absolute(timestamp, 960, 540, 1920, 1080);
    pointer.button(timestamp, 272, ButtonState::Pressed);
    std::thread::sleep(std::time::Duration::from_millis(duration_ms));
    let release_time = timestamp.saturating_add(duration_ms.min(u32::MAX as u64) as u32);
    pointer.button(release_time, 272, ButtonState::Released);
    pointer.frame();
    conn.flush().map_err(|e| anyhow!(e.to_string()))?;
    Ok(())
}
