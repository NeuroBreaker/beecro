use crate::core::config::GatherConfig;
use crate::core::ipc::focus_game;
use crate::core::launch::{run_box, saved_display, saved_socket};
use crate::core::patterns::PatternKind;
use gtk::{
    Adjustment,
    Align::{End, Start},
    Box as GtkBox, Button, ComboBoxText, Label,
    Orientation::{Horizontal, Vertical},
    SpinButton, glib,
    prelude::*,
};
use gtk4 as gtk;
use std::{
    process::{Child, Command},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

type ChildSlot = Arc<Mutex<Option<Child>>>;

/// Keeps the helper process alive for as long as the application runs.
///
/// Even a full Stop only pauses it: terminating the helper destroys its
/// virtual devices and forces the compositor to install a new keymap in the
/// game on the next Start, which can crash Nightcap.
pub struct GatherSession {
    child: ChildSlot,
}

impl Drop for GatherSession {
    fn drop(&mut self) {
        terminate(&self.child);
    }
}

pub fn build_page() -> (GtkBox, GatherSession) {
    let child: ChildSlot = Arc::new(Mutex::new(None));

    let page = GtkBox::builder()
        .orientation(Vertical)
        .spacing(16)
        .halign(Start)
        .valign(End)
        .margin_top(24)
        .margin_start(24)
        .margin_end(24)
        .margin_bottom(24)
        .vexpand(true)
        .build();

    let status = Label::new(Some("Stopped"));
    status.set_halign(Start);

    let start_btn = Button::with_label("Start");
    let pause_btn = Button::with_label("Pause");
    let stop_btn = Button::with_label("Stop");
    let connect_btn = Button::with_label("Connect");

    let controls = GtkBox::new(Horizontal, 12);
    controls.append(&start_btn);
    controls.append(&pause_btn);
    controls.append(&stop_btn);
    controls.append(&connect_btn);

    let (columns_label, columns) = number_field("Columns", 6.0, 200.0, 1.0);
    let (rows_label, rows) = number_field("Rows", 5.0, 200.0, 1.0);
    let (hold_label, hold) = number_field("Hold (ms)", 320.0, 5_000.0, 40.0);

    let pattern_label = Label::new(Some("Pattern"));
    pattern_label.set_halign(Start);
    let pattern = ComboBoxText::new();
    for kind in PatternKind::ALL {
        pattern.append(Some(kind.as_str()), kind.label());
    }
    pattern.set_active_id(Some(PatternKind::default().as_str()));
    pattern.set_halign(End);

    let pattern_row = GtkBox::new(Horizontal, 12);
    pattern_row.append(&pattern_label);
    pattern_row.append(&pattern);

    let field = GtkBox::new(Vertical, 6);
    for (label, spin) in [
        (&columns_label, &columns),
        (&rows_label, &rows),
        (&hold_label, &hold),
    ] {
        let row = GtkBox::new(Horizontal, 12);
        label.set_halign(Start);
        spin.set_halign(End);
        row.append(label);
        row.append(spin);
        field.append(&row);
    }
    field.append(&pattern_row);

    // Connect launches the nested compositor and the game inside it.
    let connect_status = status.clone();
    connect_btn.connect_clicked(move |_| {
        let status = connect_status.clone();
        status.set_text("Connecting...");
        // Local spawn keeps the GTK label on the main thread while the async
        // launcher runs on the Tokio runtime entered by `#[tokio::main]`.
        glib::spawn_future_local(async move {
            match run_box().await {
                Ok(()) => status.set_text("Connected"),
                Err(error) => {
                    eprintln!("failed to launch the nested compositor: {error:#}");
                    status.set_text("Connect failed");
                }
            }
        });
    });

    // Start spawns a separate helper process. It connects to the nested
    // Wayland display directly, so neither GTK nor the main process have to
    // know anything about virtual devices.
    let start_child = Arc::clone(&child);
    let start_status = status.clone();
    start_btn.connect_clicked(move |_| {
        let mut slot = start_child.lock().expect("gather child mutex");
        if let Some(process) = slot.as_ref() {
            // The helper is still alive (possibly paused). Resuming it keeps
            // its virtual devices — and the game's keymap — untouched.
            signal(process, libc::SIGUSR2);
            start_status.set_text("Gathering");
            return;
        }

        let (Some(display), Some(socket)) = (saved_display(), saved_socket()) else {
            start_status.set_text("Connect first");
            return;
        };
        // Make sure the injected events land on the game, not on another
        // window of the nested session.
        focus_game(&socket);

        let config = GatherConfig::new(
            display,
            columns.value() as u32,
            rows.value() as u32,
            hold.value() as u64,
            pattern
                .active_id()
                .and_then(|id| PatternKind::parse(&id))
                .unwrap_or_default(),
        );
        let executable = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                start_status.set_text(&format!("No executable: {error}"));
                return;
            }
        };

        let args = vec![
            "--gather".to_owned(),
            config.display.clone(),
            config.cols.to_string(),
            config.rows.to_string(),
            config.hold_ms.to_string(),
            config.pattern.as_str().to_owned(),
        ];
        match Command::new(executable).args(args).spawn() {
            Ok(process) => {
                *slot = Some(process);
                start_status.set_text("Gathering");
            }
            Err(error) => start_status.set_text(&format!("Failed: {error}")),
        }
    });

    let pause_child = Arc::clone(&child);
    let pause_status = status.clone();
    pause_btn.connect_clicked(move |_| {
        let slot = pause_child.lock().expect("gather child mutex");
        match slot.as_ref() {
            Some(process) => {
                signal(process, libc::SIGUSR1);
                pause_status.set_text("Paused");
            }
            None => pause_status.set_text("Not gathering"),
        }
    });

    let stop_child = Arc::clone(&child);
    let stop_status = status.clone();
    stop_btn.connect_clicked(move |_| {
        let slot = stop_child.lock().expect("gather child mutex");
        if let Some(process) = slot.as_ref() {
            signal(process, libc::SIGUSR1);
        }
        stop_status.set_text("Stopped");
    });

    // Reflect an unexpected helper exit (for example a lost Wayland socket).
    let watch_child = Arc::clone(&child);
    let watch_status = status.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(700), move || {
        let mut slot = watch_child.lock().expect("gather child mutex");
        if let Some(process) = slot.as_mut() {
            if let Ok(Some(_)) = process.try_wait() {
                *slot = None;
                watch_status.set_text("Helper exited");
            }
        }
        glib::ControlFlow::Continue
    });

    page.append(&status);
    page.append(&controls);
    page.append(&field);
    (page, GatherSession { child })
}

fn number_field(label: &str, value: f64, max: f64, min: f64) -> (Label, SpinButton) {
    let adjustment = Adjustment::new(value, min, max, 1.0, 1.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_width_request(90);
    (Label::new(Some(label)), spin)
}

fn signal(process: &Child, signal: libc::c_int) {
    // SAFETY: kill() only sends a signal to a known child process id.
    unsafe { libc::kill(process.id() as libc::pid_t, signal) };
}

/// Ask the helper to stop instead of killing it outright: it releases the
/// pressed key and the mouse button before exiting. Only a helper that ignores
/// SIGTERM is killed as a last resort.
fn terminate(slot: &ChildSlot) {
    let Some(mut process) = slot.lock().expect("gather child mutex").take() else {
        return;
    };

    signal(&process, libc::SIGTERM);

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match process.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => break,
        }
    }
    let _ = process.kill();
    let _ = process.wait();
}
