//! Raw Wayland input injection.
//!
//! Both input devices are created inside the nested compositor that hosts the
//! game. Because the compositor routes virtual input exactly like real input,
//! the game receives it even when it is not the focused window of the outer
//! session — that is what makes the macro work in the background.

use std::{
    fs::File,
    os::fd::AsFd,
    os::unix::fs::DirBuilderExt,
    path::Path,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, anyhow};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_pointer::{Axis, ButtonState},
        wl_registry,
        wl_seat::WlSeat,
    },
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};
use xkbcommon::xkb;

use super::env::runtime_dir;
use super::navigate::MovementKey;

const BTN_LEFT: u32 = 0x110;

#[derive(Default)]
struct InputState {
    seat: Option<WlSeat>,
    keyboard_manager: Option<ZwpVirtualKeyboardManagerV1>,
    pointer_manager: Option<ZwlrVirtualPointerManagerV1>,
}

macro_rules! ignore_events {
    ($interface:ty) => {
        impl Dispatch<$interface, ()> for InputState {
            fn event(
                _: &mut Self,
                _: &$interface,
                _: <$interface as Proxy>::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    };
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for InputState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

ignore_events!(WlSeat);
ignore_events!(ZwpVirtualKeyboardManagerV1);
ignore_events!(ZwpVirtualKeyboardV1);
ignore_events!(ZwlrVirtualPointerManagerV1);
ignore_events!(ZwlrVirtualPointerV1);

/// Non-movement keys used by the respawn and travel sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TapKey {
    Escape,
    R,
    Enter,
    E,
    Space,
    One,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Comma,
    Period,
    I,
    O,
    PageUp,
    PageDown,
    LShift,
    Slash,
}

/// XKB keycodes looked up from a standard US layout. The virtual keyboard
/// sends exactly these keycodes, so the compositor never has to translate
/// between evdev and XKB numbering.
#[derive(Clone, Copy)]
struct Keycodes {
    w: u32,
    a: u32,
    s: u32,
    d: u32,
    escape: u32,
    r: u32,
    enter: u32,
    e: u32,
    space: u32,
    one: u32,
    two: u32,
    three: u32,
    four: u32,
    five: u32,
    six: u32,
    seven: u32,
    comma: u32,
    period: u32,
    i: u32,
    o: u32,
    page_up: u32,
    page_down: u32,
    lshift: u32,
    slash: u32,
}

fn standard_keymap() -> Result<(String, Keycodes)> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_ENVIRONMENT_NAMES);
    let keymap = xkb::Keymap::new_from_names(
        &context,
        "evdev",
        "pc105",
        "us",
        "",
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )
    .ok_or_else(|| anyhow!("could not compile a US XKB keymap"))?;

    let targets = [
        xkb::Keysym::from_char('w'),
        xkb::Keysym::from_char('a'),
        xkb::Keysym::from_char('s'),
        xkb::Keysym::from_char('d'),
        xkb::Keysym::Escape,
        xkb::Keysym::from_char('r'),
        xkb::Keysym::Return,
        xkb::Keysym::from_char('e'),
        xkb::Keysym::space,
        xkb::Keysym::from_char('1'),
        xkb::Keysym::from_char('2'),
        xkb::Keysym::from_char('3'),
        xkb::Keysym::from_char('4'),
        xkb::Keysym::from_char('5'),
        xkb::Keysym::from_char('6'),
        xkb::Keysym::from_char('7'),
        xkb::Keysym::comma,
        xkb::Keysym::period,
        xkb::Keysym::from_char('i'),
        xkb::Keysym::from_char('o'),
        xkb::Keysym::Page_Up,
        xkb::Keysym::Page_Down,
        xkb::Keysym::Shift_L,
        xkb::Keysym::slash,
    ];
    let mut found = [None; 24];
    let state = xkb::State::new(&keymap);

    for raw in keymap.min_keycode().raw()..=keymap.max_keycode().raw() {
        let symbols = state.key_get_syms(xkb::Keycode::new(raw));
        for (index, keysym) in targets.iter().enumerate() {
            if found[index].is_none() && symbols.contains(keysym) {
                found[index] = Some(raw);
            }
        }
    }

    let mut codes = found.into_iter().flatten();
    let keycodes = Keycodes {
        w: codes.next().context("keymap has no W key")?,
        a: codes.next().context("keymap has no A key")?,
        s: codes.next().context("keymap has no S key")?,
        d: codes.next().context("keymap has no D key")?,
        escape: codes.next().context("keymap has no Escape key")?,
        r: codes.next().context("keymap has no R key")?,
        enter: codes.next().context("keymap has no Enter key")?,
        e: codes.next().context("keymap has no E key")?,
        space: codes.next().context("keymap has no space key")?,
        one: codes.next().context("keymap has no 1 key")?,
        two: codes.next().context("keymap has no 2 key")?,
        three: codes.next().context("keymap has no 3 key")?,
        four: codes.next().context("keymap has no 4 key")?,
        five: codes.next().context("keymap has no 5 key")?,
        six: codes.next().context("keymap has no 6 key")?,
        seven: codes.next().context("keymap has no 7 key")?,
        comma: codes.next().context("keymap has no comma key")?,
        period: codes.next().context("keymap has no period key")?,
        i: codes.next().context("keymap has no I key")?,
        o: codes.next().context("keymap has no O key")?,
        page_up: codes.next().context("keymap has no Page Up key")?,
        page_down: codes.next().context("keymap has no Page Down key")?,
        lshift: codes.next().context("keymap has no left Shift key")?,
        slash: codes.next().context("keymap has no slash key")?,
    };

    let text = keymap.get_as_string(xkb::KEYMAP_FORMAT_TEXT_V1);
    Ok((text, keycodes))
}

fn evdev_keycode(xkb_keycode: u32) -> u32 {
    xkb_keycode.saturating_sub(8)
}

pub struct InputBackend {
    state: InputState,
    connection: Connection,
    queue: EventQueue<InputState>,
    keyboard: ZwpVirtualKeyboardV1,
    pointer: ZwlrVirtualPointerV1,
    keycodes: Keycodes,
    keymap_path: std::path::PathBuf,
    started: Instant,
    held_keys: Vec<u32>,
    button_held: bool,
}

impl InputBackend {
    /// Connect to `WAYLAND_DISPLAY` of the current process and create one
    /// virtual keyboard and one virtual pointer on its seat.
    pub fn connect() -> Result<Self> {
        let connection = Connection::connect_to_env()
            .map_err(|error| anyhow!("could not connect to the nested Wayland display: {error}"))?;
        let (globals, mut queue) = registry_queue_init::<InputState>(&connection)
            .map_err(|error| anyhow!("could not read Wayland globals: {error}"))?;
        let handle = queue.handle();
        let mut state = InputState::default();

        let seat = globals
            .bind::<WlSeat, _, _>(&handle, 1..=7, ())
            .map_err(|error| anyhow!("compositor has no seat: {error}"))?;
        let keyboard_manager = globals
            .bind::<ZwpVirtualKeyboardManagerV1, _, _>(&handle, 1..=1, ())
            .map_err(|error| anyhow!("compositor has no virtual keyboard protocol: {error}"))?;
        let pointer_manager = globals
            .bind::<ZwlrVirtualPointerManagerV1, _, _>(&handle, 1..=2, ())
            .map_err(|error| anyhow!("compositor has no virtual pointer protocol: {error}"))?;

        state.seat = Some(seat);
        state.keyboard_manager = Some(keyboard_manager);
        state.pointer_manager = Some(pointer_manager);
        queue
            .roundtrip(&mut state)
            .context("Wayland handshake failed")?;

        let seat = state
            .seat
            .clone()
            .context("seat was not announced by the compositor")?;
        let keyboard_manager = state
            .keyboard_manager
            .clone()
            .context("virtual keyboard manager was not announced")?;
        let pointer_manager = state
            .pointer_manager
            .clone()
            .context("virtual pointer manager was not announced")?;

        let keyboard = keyboard_manager.create_virtual_keyboard(&seat, &handle, ());
        let pointer = pointer_manager.create_virtual_pointer(Some(&seat), &handle, ());
        queue
            .roundtrip(&mut state)
            .context("virtual device creation failed")?;

        let (keymap_text, keycodes) = standard_keymap()?;
        let keymap_path = Path::new(&runtime_dir()?)
            .join("beecro")
            .join(format!("keymap-{}.xkb", std::process::id()));
        if let Some(parent) = keymap_path.parent() {
            std::fs::DirBuilder::new()
                .mode(0o700)
                .recursive(true)
                .create(parent)?;
        }
        std::fs::write(&keymap_path, keymap_text.as_bytes())
            .with_context(|| format!("could not write {}", keymap_path.display()))?;
        let keymap_file = File::open(&keymap_path)
            .with_context(|| format!("could not open {}", keymap_path.display()))?;

        keyboard.keymap(
            xkb::KEYMAP_FORMAT_TEXT_V1,
            keymap_file.as_fd(),
            keymap_text.len() as u32,
        );
        connection.flush().context("could not send the keymap")?;

        Ok(Self {
            state,
            connection,
            queue,
            keyboard,
            pointer,
            keycodes,
            keymap_path,
            started: Instant::now(),
            held_keys: Vec::new(),
            button_held: false,
        })
    }

    /// Monotonic, non-zero millisecond timestamp shared by both devices.
    fn now(&self) -> u32 {
        (self.started.elapsed().as_millis() as u32).saturating_add(1)
    }

    /// XKB keycodes start at 8 while the input protocol uses evdev keycodes.
    /// wlroots adds that offset when it forwards a virtual key event, so the
    /// value sent on the wire has to be the XKB keycode minus eight.
    pub fn keycodes(&self, keys: &[MovementKey]) -> Vec<u32> {
        keys.iter()
            .map(|key| {
                let xkb = match key {
                    MovementKey::W => self.keycodes.w,
                    MovementKey::A => self.keycodes.a,
                    MovementKey::S => self.keycodes.s,
                    MovementKey::D => self.keycodes.d,
                };
                evdev_keycode(xkb)
            })
            .collect()
    }

    pub fn tap_keycode(&self, key: TapKey) -> u32 {
        let xkb = match key {
            TapKey::Escape => self.keycodes.escape,
            TapKey::R => self.keycodes.r,
            TapKey::Enter => self.keycodes.enter,
            TapKey::E => self.keycodes.e,
            TapKey::Space => self.keycodes.space,
            TapKey::One => self.keycodes.one,
            TapKey::Two => self.keycodes.two,
            TapKey::Three => self.keycodes.three,
            TapKey::Four => self.keycodes.four,
            TapKey::Five => self.keycodes.five,
            TapKey::Six => self.keycodes.six,
            TapKey::Seven => self.keycodes.seven,
            TapKey::Comma => self.keycodes.comma,
            TapKey::Period => self.keycodes.period,
            TapKey::I => self.keycodes.i,
            TapKey::O => self.keycodes.o,
            TapKey::PageUp => self.keycodes.page_up,
            TapKey::PageDown => self.keycodes.page_down,
            TapKey::LShift => self.keycodes.lshift,
            TapKey::Slash => self.keycodes.slash,
        };
        evdev_keycode(xkb)
    }

    /// Press the left button once and keep it down for the whole gather run.
    pub fn hold_left_button(&mut self) -> Result<()> {
        if self.button_held {
            return Ok(());
        }
        let time = self.now();
        self.pointer.motion_absolute(time, 960, 540, 1920, 1080);
        self.pointer.button(time, BTN_LEFT, ButtonState::Pressed);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not press the left button")?;
        self.button_held = true;
        Ok(())
    }

    pub fn release_left_button(&mut self) -> Result<()> {
        if self.button_held {
            let time = self.now();
            self.pointer.button(time, BTN_LEFT, ButtonState::Released);
            self.pointer.frame();
            self.connection
                .flush()
                .context("could not release the left button")?;
            self.button_held = false;
        }
        Ok(())
    }

    /// Move the virtual pointer to an absolute screenshot coordinate.
    pub fn move_pointer(&mut self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        let width = width.max(1);
        let height = height.max(1);
        let x = x.min(width - 1);
        let y = y.min(height - 1);
        let time = self.now();
        self.pointer.motion_absolute(time, x, y, width, height);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not move the virtual pointer")
    }

    /// Click the left button at an absolute screenshot coordinate without
    /// leaving the button held for gathering.
    pub fn click_pointer(&mut self, x: u32, y: u32, width: u32, height: u32) -> Result<()> {
        if self.button_held {
            self.release_left_button()?;
        }
        self.move_pointer(x, y, width, height)?;
        let time = self.now();
        self.pointer.button(time, BTN_LEFT, ButtonState::Pressed);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not press the virtual pointer button")?;
        std::thread::sleep(Duration::from_millis(20));
        let time = self.now();
        self.pointer.button(time, BTN_LEFT, ButtonState::Released);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not release the virtual pointer button")
    }

    /// Drag with the left button between two absolute screenshot coordinates.
    pub fn drag_left(
        &mut self,
        from_x: u32,
        from_y: u32,
        to_x: u32,
        to_y: u32,
        width: u32,
        height: u32,
    ) -> Result<()> {
        if self.button_held {
            self.release_left_button()?;
        }
        let width = width.max(1);
        let height = height.max(1);
        let clamp_x = |value: u32| value.min(width - 1);
        let clamp_y = |value: u32| value.min(height - 1);
        self.move_pointer(clamp_x(from_x), clamp_y(from_y), width, height)?;
        let time = self.now();
        self.pointer.button(time, BTN_LEFT, ButtonState::Pressed);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not start the virtual pointer drag")?;
        std::thread::sleep(Duration::from_millis(20));
        for step in 1..=5_u32 {
            let x = clamp_x(from_x + (to_x.saturating_sub(from_x) * step) / 5);
            let y = clamp_y(from_y + (to_y.saturating_sub(from_y) * step) / 5);
            let time = self.now();
            self.pointer.motion_absolute(time, x, y, width, height);
            self.pointer.frame();
            self.connection
                .flush()
                .context("could not move the virtual pointer during a drag")?;
            std::thread::sleep(Duration::from_millis(5));
        }
        let time = self.now();
        self.pointer.button(time, BTN_LEFT, ButtonState::Released);
        self.pointer.frame();
        self.connection
            .flush()
            .context("could not finish the virtual pointer drag")
    }

    /// Scroll the mouse wheel at an absolute screenshot coordinate. Positive
    /// steps scroll down, negative steps scroll up.
    pub fn scroll_pointer(
        &mut self,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        steps: i32,
    ) -> Result<()> {
        if steps == 0 {
            return Ok(());
        }
        self.move_pointer(x, y, width, height)?;
        let direction = if steps > 0 { 1.0 } else { -1.0 };
        for _ in 0..steps.unsigned_abs() {
            let time = self.now();
            self.pointer
                .axis(time, Axis::VerticalScroll, 10.0 * direction);
            self.pointer.frame();
            self.connection
                .flush()
                .context("could not scroll the virtual pointer")?;
        }
        Ok(())
    }

    /// Release every movement key still held. Keeping track of them is what
    /// makes Pause/Stop leave the game with no stuck input (including the two
    /// keys of a diagonal step).
    pub fn release_keys(&mut self) -> Result<()> {
        if self.held_keys.is_empty() {
            return Ok(());
        }
        let held = std::mem::take(&mut self.held_keys);
        for keycode in held {
            self.keyboard.key(self.now(), keycode, 0);
        }
        self.connection
            .flush()
            .context("could not release movement keys")?;
        Ok(())
    }

    /// Press keys without scheduling their release yet. Used by the cannon
    /// approach and aim sequence, which overlap held movement keys.
    pub fn press_keys(&mut self, keys: &[u32]) -> Result<()> {
        let mut changed = false;
        for &keycode in keys {
            if !self.held_keys.contains(&keycode) {
                self.keyboard.key(self.now(), keycode, 1);
                self.held_keys.push(keycode);
                changed = true;
            }
        }
        if changed {
            self.connection.flush().context("could not press keys")?;
        }
        Ok(())
    }

    /// Release only the listed keys, keeping any other held key pressed.
    pub fn release_some(&mut self, keys: &[u32]) -> Result<()> {
        let mut changed = false;
        let held = std::mem::take(&mut self.held_keys);
        for keycode in held {
            if keys.contains(&keycode) {
                self.keyboard.key(self.now(), keycode, 0);
                changed = true;
            } else {
                self.held_keys.push(keycode);
            }
        }
        if changed {
            self.connection.flush().context("could not release keys")?;
        }
        Ok(())
    }

    pub fn release_all(&mut self) -> Result<()> {
        self.release_keys()?;
        self.release_left_button()
    }

    pub fn button_held(&self) -> bool {
        self.button_held
    }

    /// Tap a non-movement key once. Returns `true` when the full hold
    /// finished, or `false` when `interrupted` stopped it early. The key is
    /// released on both paths so Pause/Stop can never leave it stuck down.
    pub fn tap_key(
        &mut self,
        key: TapKey,
        hold: Duration,
        interrupted: impl Fn() -> bool,
    ) -> Result<bool> {
        if interrupted() {
            return Ok(false);
        }
        let keycode = self.tap_keycode(key);
        self.keyboard.key(self.now(), keycode, 1);
        self.connection
            .flush()
            .context("could not press helper key")?;

        let deadline = Instant::now() + hold;
        while Instant::now() < deadline && !interrupted() {
            std::thread::sleep(Duration::from_millis(5));
        }

        self.keyboard.key(self.now(), keycode, 0);
        let release = self
            .connection
            .flush()
            .context("could not release helper key");
        let _ = self.queue.dispatch_pending(&mut self.state);
        release?;
        Ok(!interrupted())
    }

    /// Hold `keys` until the character has covered `tiles`, integrating the
    /// live movement speed so Haste and other buffs change the hold time
    /// dynamically. Diagonal legs hold two keys at once.
    /// Returns the distance still to cover, in tiles, when interrupted early.
    pub fn walk_tiles(
        &mut self,
        keys: &[u32],
        tiles: f32,
        speed: impl Fn() -> f64,
        mut interrupted: impl FnMut() -> bool,
    ) -> Result<f32> {
        self.release_keys()?;
        if interrupted() {
            return Ok(tiles.max(0.0));
        }
        for keycode in keys {
            self.keyboard.key(self.now(), *keycode, 1);
        }
        if !keys.is_empty() {
            self.connection
                .flush()
                .context("could not press movement keys")?;
            self.held_keys.extend_from_slice(keys);
        }

        let remaining = self.wait_tiles(tiles, speed, &mut interrupted)?;
        self.release_keys()?;
        Ok(remaining)
    }

    /// Wait while the held keys carry the character for `tiles`, updating the
    /// remaining distance from the current effective speed. Returns the
    /// uncovered distance in tiles when interrupted early, otherwise zero.
    pub fn wait_tiles(
        &mut self,
        tiles: f32,
        speed: impl Fn() -> f64,
        mut interrupted: impl FnMut() -> bool,
    ) -> Result<f32> {
        let mut remaining = tiles.max(0.0) as f64 * 4.0;
        let mut last = Instant::now();
        while remaining > 0.0 {
            if interrupted() {
                break;
            }
            let now = Instant::now();
            let current = speed().max(0.1);
            remaining -= current * now.duration_since(last).as_secs_f64();
            last = now;
            if remaining <= 0.0 {
                break;
            }
            let sleep_ms = ((remaining / current) * 1000.0).clamp(1.0, 5.0) as u64;
            std::thread::sleep(Duration::from_millis(sleep_ms));
        }

        // Keep the event queue alive; the compositor may send seat or keymap
        // events while we are injecting input.
        let _ = self.queue.dispatch_pending(&mut self.state);
        Ok((remaining.max(0.0) / 4.0) as f32)
    }
}

impl Drop for InputBackend {
    fn drop(&mut self) {
        let _ = self.release_all();
        let _ = std::fs::remove_file(&self.keymap_path);
    }
}

#[cfg(test)]
mod tests {
    use super::{evdev_keycode, standard_keymap};

    #[test]
    fn keymap_uses_standard_keycodes() {
        let (text, codes) = standard_keymap().expect("US keymap should compile");
        assert!(text.contains("xkb_keymap"));
        assert_eq!((codes.w, codes.a, codes.s, codes.d), (25, 38, 39, 40));
        assert_eq!(
            (
                codes.escape,
                codes.r,
                codes.enter,
                codes.e,
                codes.space,
                codes.one,
                codes.comma,
            ),
            (9, 27, 36, 26, 65, 10, 59)
        );
        assert_eq!(
            (
                codes.two,
                codes.three,
                codes.four,
                codes.five,
                codes.six,
                codes.seven
            ),
            (11, 12, 13, 14, 15, 16)
        );
        assert_eq!(codes.period, 60);
        assert_eq!(codes.i, 31);
        assert_eq!(codes.o, 32);
        assert_eq!(codes.page_up, 112);
        assert_eq!(codes.page_down, 117);
        assert_eq!(codes.lshift, 50);
        assert_eq!(codes.slash, 61);
        // wlroots shifts virtual key events by the XKB keycode offset.
        assert_eq!(
            (
                evdev_keycode(codes.w),
                evdev_keycode(codes.a),
                evdev_keycode(codes.s),
                evdev_keycode(codes.d),
            ),
            (17, 30, 31, 32)
        );
        assert_eq!(
            (
                evdev_keycode(codes.escape),
                evdev_keycode(codes.r),
                evdev_keycode(codes.enter),
                evdev_keycode(codes.e),
                evdev_keycode(codes.space),
                evdev_keycode(codes.comma),
            ),
            (1, 19, 28, 18, 57, 51)
        );
        assert_eq!(
            (
                evdev_keycode(codes.two),
                evdev_keycode(codes.three),
                evdev_keycode(codes.four),
                evdev_keycode(codes.five),
                evdev_keycode(codes.six),
                evdev_keycode(codes.seven),
            ),
            (3, 4, 5, 6, 7, 8)
        );
        assert_eq!(evdev_keycode(codes.period), 52);
        assert_eq!(evdev_keycode(codes.i), 23);
        assert_eq!(evdev_keycode(codes.o), 24);
        assert_eq!(evdev_keycode(codes.page_up), 104);
        assert_eq!(evdev_keycode(codes.page_down), 109);
        assert_eq!(evdev_keycode(codes.lshift), 42);
        assert_eq!(evdev_keycode(codes.slash), 53);
    }
}
