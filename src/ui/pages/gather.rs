use crate::core::config::GatherConfig;
use crate::core::ipc::focus_game;
use crate::core::launch::{run_box, saved_display, saved_socket};
use crate::core::patterns::{PatternKind, PatternOptions, PatternSize};
use crate::core::route::{FieldKind, MoveMethod, ReturnMethod, SprinklerKind};
use crate::log_error;
use gtk::{
    Adjustment,
    Align::{End, Start},
    Box as GtkBox, Button, CheckButton, ComboBoxText, Label,
    Orientation::{Horizontal, Vertical},
    SpinButton, glib,
    prelude::*,
};
use gtk4 as gtk;
use std::{
    cell::{Cell, RefCell},
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

struct GatherChild {
    process: Child,
    idle: bool,
}

type ChildSlot = Arc<Mutex<Option<GatherChild>>>;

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

pub fn build_page(
    base_speed: Rc<Cell<f64>>,
    sensitivity: Rc<Cell<f64>>,
    account: u32,
    config: Rc<RefCell<GatherConfig>>,
) -> (GtkBox, GatherSession) {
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

    let (hive_label, hive_slot) = number_field_step("Hive slot", 6.0, 1.0, 6.0, 1.0);
    let (bees_label, hive_bees) = number_field_step("Hive bees", 50.0, 0.0, 50.0, 1.0);
    let (full_label, full_percent) = number_field_step("Full at (%)", 95.0, 1.0, 100.0, 1.0);
    let (ocr_interval_label, ocr_interval) =
        number_field_step("OCR every (ms)", 5_000.0, 500.0, 300_000.0, 500.0);
    let ocr_enabled = CheckButton::with_label("Detect full backpack (OCR)");
    ocr_enabled.set_active(true);
    ocr_enabled.set_halign(Start);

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

    let pattern_size_label = Label::new(Some("Pattern size"));
    pattern_size_label.set_halign(Start);
    let pattern_size = ComboBoxText::new();
    for size in PatternSize::ALL {
        pattern_size.append(Some(size.as_str()), size.label());
    }
    pattern_size.set_active_id(Some(PatternSize::default().as_str()));
    pattern_size.set_halign(End);
    let pattern_size_row = GtkBox::new(Horizontal, 12);
    pattern_size_row.append(&pattern_size_label);
    pattern_size_row.append(&pattern_size);

    let (pattern_reps_label, pattern_reps) = number_field_step("Pattern reps", 3.0, 1.0, 9.0, 1.0);
    let facing_corner = CheckButton::with_label("Facing corner");
    facing_corner.set_halign(Start);
    let invert_fb = CheckButton::with_label("Invert F/B");
    invert_fb.set_halign(Start);
    let invert_lr = CheckButton::with_label("Invert L/R");
    invert_lr.set_halign(Start);

    let field_label = Label::new(Some("Field"));
    field_label.set_halign(Start);
    let field = ComboBoxText::new();
    for kind in FieldKind::ALL {
        field.append(Some(kind.as_str()), kind.label());
    }
    field.set_active_id(Some(FieldKind::default().as_str()));
    field.set_halign(End);

    let reset_field_btn = Button::with_label("Reset field defaults");
    reset_field_btn.set_tooltip_text(Some("Restore the selected field's Natro defaults"));

    let field_row = GtkBox::new(Horizontal, 12);
    field_row.append(&field_label);
    field_row.append(&field);
    field_row.append(&reset_field_btn);

    let move_method_label = Label::new(Some("Move method"));
    move_method_label.set_halign(Start);
    let move_method = ComboBoxText::new();
    for method in MoveMethod::ALL {
        move_method.append(Some(method.as_str()), method.label());
    }
    move_method.set_active_id(Some(MoveMethod::default().as_str()));
    move_method.set_halign(End);

    let move_method_row = GtkBox::new(Horizontal, 12);
    move_method_row.append(&move_method_label);
    move_method_row.append(&move_method);

    let return_method_label = Label::new(Some("To hive by"));
    return_method_label.set_halign(Start);
    let return_method = ComboBoxText::new();
    for method in ReturnMethod::ALL {
        return_method.append(Some(method.as_str()), method.label());
    }
    return_method.set_active_id(Some(ReturnMethod::default().as_str()));
    return_method.set_halign(End);
    return_method.set_tooltip_text(Some(
        "Walk back to the hive or reset when the backpack is full",
    ));

    let return_method_row = GtkBox::new(Horizontal, 12);
    return_method_row.append(&return_method_label);
    return_method_row.append(&return_method);

    let sprinkler_label = Label::new(Some("Sprinkler"));
    sprinkler_label.set_halign(Start);
    let sprinkler = ComboBoxText::new();
    for kind in SprinklerKind::ALL {
        sprinkler.append(Some(kind.as_str()), kind.label());
    }
    sprinkler.set_active_id(Some(SprinklerKind::default().as_str()));
    sprinkler.set_halign(End);

    let sprinkler_row = GtkBox::new(Horizontal, 12);
    sprinkler_row.append(&sprinkler_label);
    sprinkler_row.append(&sprinkler);

    let options = GtkBox::new(Vertical, 6);
    options.append(&field_row);
    options.append(&move_method_row);
    options.append(&return_method_row);
    options.append(&sprinkler_row);
    options.append(&pattern_row);
    options.append(&pattern_size_row);
    let pattern_reps_row = GtkBox::new(Horizontal, 12);
    pattern_reps_label.set_halign(Start);
    pattern_reps.set_halign(End);
    pattern_reps_row.append(&pattern_reps_label);
    pattern_reps_row.append(&pattern_reps);
    options.append(&pattern_reps_row);
    options.append(&facing_corner);
    options.append(&invert_fb);
    options.append(&invert_lr);
    options.append(&ocr_enabled);
    for (label, spin) in [
        (&hive_label, &hive_slot),
        (&bees_label, &hive_bees),
        (&full_label, &full_percent),
        (&ocr_interval_label, &ocr_interval),
    ] {
        let row = GtkBox::new(Horizontal, 12);
        label.set_halign(Start);
        spin.set_halign(End);
        row.append(label);
        row.append(spin);
        options.append(&row);
    }

    let initial = config.borrow().clone();
    hive_slot.set_value(initial.hive_slot as f64);
    hive_bees.set_value(initial.hive_bees as f64);
    full_percent.set_value(initial.full_percent as f64);
    ocr_interval.set_value(initial.ocr_interval_ms as f64);
    ocr_enabled.set_active(initial.ocr_enabled);
    pattern.set_active_id(Some(initial.pattern.as_str()));
    pattern_size.set_active_id(Some(initial.pattern_options.size.as_str()));
    pattern_reps.set_value(initial.pattern_options.reps as f64);
    facing_corner.set_active(initial.pattern_options.facing_corner);
    invert_fb.set_active(initial.pattern_options.invert_fb);
    invert_lr.set_active(initial.pattern_options.invert_lr);
    field.set_active_id(Some(initial.field.as_str()));
    move_method.set_active_id(Some(initial.move_method.as_str()));
    return_method.set_active_id(Some(initial.return_method.as_str()));
    sprinkler.set_active_id(Some(initial.sprinkler.as_str()));

    let persist: Rc<dyn Fn()> = {
        let config = Rc::clone(&config);
        let base_speed = Rc::clone(&base_speed);
        let sensitivity = Rc::clone(&sensitivity);
        let hive_slot = hive_slot.clone();
        let hive_bees = hive_bees.clone();
        let full_percent = full_percent.clone();
        let ocr_interval = ocr_interval.clone();
        let ocr_enabled = ocr_enabled.clone();
        let pattern = pattern.clone();
        let pattern_size = pattern_size.clone();
        let pattern_reps = pattern_reps.clone();
        let facing_corner = facing_corner.clone();
        let invert_fb = invert_fb.clone();
        let invert_lr = invert_lr.clone();
        let field = field.clone();
        let move_method = move_method.clone();
        let return_method = return_method.clone();
        let sprinkler = sprinkler.clone();
        Rc::new(move || {
            let planter = config.borrow().planter.clone();
            let settings = GatherConfig::new(
                account,
                String::new(),
                base_speed.get(),
                pattern
                    .active_id()
                    .and_then(|id| PatternKind::parse(&id))
                    .unwrap_or_default(),
            )
            .with_pattern_options(PatternOptions {
                size: pattern_size
                    .active_id()
                    .and_then(|id| PatternSize::parse(&id))
                    .unwrap_or_default(),
                reps: pattern_reps.value() as u32,
                facing_corner: facing_corner.is_active(),
                invert_fb: invert_fb.is_active(),
                invert_lr: invert_lr.is_active(),
            })
            .with_field(
                field
                    .active_id()
                    .and_then(|id| FieldKind::parse(&id))
                    .unwrap_or_default(),
            )
            .with_move_method(
                move_method
                    .active_id()
                    .and_then(|id| MoveMethod::parse(&id))
                    .unwrap_or_default(),
            )
            .with_return_method(
                return_method
                    .active_id()
                    .and_then(|id| ReturnMethod::parse(&id))
                    .unwrap_or_default(),
            )
            .with_hive_bees(hive_bees.value() as u32)
            .with_sprinkler(
                sprinkler
                    .active_id()
                    .and_then(|id| SprinklerKind::parse(&id))
                    .unwrap_or_default(),
            )
            .with_sensitivity(sensitivity.get())
            .with_hive_slot(hive_slot.value() as u32)
            .with_ocr(
                ocr_enabled.is_active(),
                ocr_interval.value() as u64,
                full_percent.value() as u32,
            )
            .with_planter(planter);
            *config.borrow_mut() = settings.clone();
            if let Err(error) = settings.save_settings(account) {
                log_error!(account, "failed to save settings: {error:#}");
            }
        })
    };
    for spin in [
        &hive_slot,
        &hive_bees,
        &full_percent,
        &ocr_interval,
        &pattern_reps,
    ] {
        let persist = Rc::clone(&persist);
        spin.connect_value_changed(move |_| persist());
    }
    for combo in [
        &pattern,
        &pattern_size,
        &move_method,
        &return_method,
        &sprinkler,
    ] {
        let persist = Rc::clone(&persist);
        combo.connect_changed(move |_| persist());
    }
    for check in [&ocr_enabled, &facing_corner, &invert_fb, &invert_lr] {
        let persist = Rc::clone(&persist);
        check.connect_toggled(move |_| persist());
    }
    let apply_field_defaults: Rc<dyn Fn(FieldKind)> = {
        let pattern = pattern.clone();
        let pattern_size = pattern_size.clone();
        let pattern_reps = pattern_reps.clone();
        let facing_corner = facing_corner.clone();
        let invert_fb = invert_fb.clone();
        let invert_lr = invert_lr.clone();
        let full_percent = full_percent.clone();
        Rc::new(move |field| {
            let defaults = field.defaults();
            pattern.set_active_id(Some(defaults.pattern.as_str()));
            pattern_size.set_active_id(Some(defaults.pattern_options.size.as_str()));
            pattern_reps.set_value(defaults.pattern_options.reps as f64);
            facing_corner.set_active(defaults.pattern_options.facing_corner);
            invert_fb.set_active(defaults.pattern_options.invert_fb);
            invert_lr.set_active(defaults.pattern_options.invert_lr);
            full_percent.set_value(defaults.full_percent as f64);
        })
    };
    let apply_for_change = Rc::clone(&apply_field_defaults);
    let persist_for_field = Rc::clone(&persist);
    field.connect_changed(move |combo| {
        let kind = combo
            .active_id()
            .and_then(|id| FieldKind::parse(&id))
            .unwrap_or_default();
        apply_for_change(kind);
        persist_for_field();
    });
    let field_for_reset = field.clone();
    let apply_for_reset = Rc::clone(&apply_field_defaults);
    let persist_for_reset = Rc::clone(&persist);
    reset_field_btn.connect_clicked(move |_| {
        let kind = field_for_reset
            .active_id()
            .and_then(|id| FieldKind::parse(&id))
            .unwrap_or_default();
        apply_for_reset(kind);
        persist_for_reset();
    });

    // Connect launches the nested compositor and the game inside it.
    let connect_status = status.clone();
    let connecting = Rc::new(Cell::new(false));
    let connect_button = connect_btn.clone();
    connect_btn.connect_clicked(move |_| {
        if connecting.replace(true) {
            return;
        }
        let status = connect_status.clone();
        let connecting = Rc::clone(&connecting);
        let button = connect_button.clone();
        status.set_text("Connecting...");
        button.set_sensitive(false);
        // Local spawn keeps the GTK label on the main thread while the async
        // launcher runs on the Tokio runtime entered by `#[tokio::main]`.
        glib::spawn_future_local(async move {
            let result = run_box(account).await;
            connecting.set(false);
            button.set_sensitive(true);
            match result {
                Ok(()) => status.set_text("Connected"),
                Err(error) => {
                    log_error!(account, "failed to launch the nested compositor: {error:#}");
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
    let base_speed_for_start = Rc::clone(&base_speed);
    let sensitivity_for_start = Rc::clone(&sensitivity);
    start_btn.connect_clicked(move |_| {
        let kind = pattern
            .active_id()
            .and_then(|id| PatternKind::parse(&id))
            .unwrap_or_default();
        let field_kind = field
            .active_id()
            .and_then(|id| FieldKind::parse(&id))
            .unwrap_or_default();
        let move_method_kind = move_method
            .active_id()
            .and_then(|id| MoveMethod::parse(&id))
            .unwrap_or_default();
        let return_method_kind = return_method
            .active_id()
            .and_then(|id| ReturnMethod::parse(&id))
            .unwrap_or_default();
        let sprinkler_kind = sprinkler
            .active_id()
            .and_then(|id| SprinklerKind::parse(&id))
            .unwrap_or_default();
        let planter = config.borrow().planter.clone();
        let settings = GatherConfig::new(account, String::new(), base_speed_for_start.get(), kind)
            .with_planter(planter)
            .with_pattern_options(PatternOptions {
                size: pattern_size
                    .active_id()
                    .and_then(|id| PatternSize::parse(&id))
                    .unwrap_or_default(),
                reps: pattern_reps.value() as u32,
                facing_corner: facing_corner.is_active(),
                invert_fb: invert_fb.is_active(),
                invert_lr: invert_lr.is_active(),
            })
            .with_field(field_kind)
            .with_move_method(move_method_kind)
            .with_return_method(return_method_kind)
            .with_hive_bees(hive_bees.value() as u32)
            .with_sprinkler(sprinkler_kind)
            .with_sensitivity(sensitivity_for_start.get())
            .with_hive_slot(hive_slot.value() as u32)
            .with_ocr(
                ocr_enabled.is_active(),
                ocr_interval.value() as u64,
                full_percent.value() as u32,
            );
        let mut slot = start_child.lock().expect("gather child mutex");

        if let Some(child) = slot.as_mut() {
            if !child.idle {
                start_status.set_text("Gathering");
                return;
            }
            if let Err(error) = send_settings(&child.process, &settings) {
                start_status.set_text(&format!("Failed: {error}"));
                return;
            }
            // The helper is still alive (possibly paused or stopped). Resume
            // it with the current UI settings so its virtual devices — and the
            // game's keymap — stay untouched.
            signal(&child.process, libc::SIGUSR2);
            child.idle = false;
            start_status.set_text("Gathering");
            return;
        }

        let (Some(display), Some(socket)) = (saved_display(account), saved_socket(account)) else {
            start_status.set_text("Connect first");
            return;
        };
        // Make sure the injected events land on the game, not on another
        // window of the nested session.
        focus_game(&socket, account);

        let config = settings.with_display(display);
        let executable = match std::env::current_exe() {
            Ok(path) => path,
            Err(error) => {
                start_status.set_text(&format!("No executable: {error}"));
                return;
            }
        };

        match Command::new(executable)
            .args(config.cli_args())
            .env("BEECRO_PARENT_PID", std::process::id().to_string())
            .stdin(Stdio::null())
            .spawn()
        {
            Ok(process) => {
                *slot = Some(GatherChild {
                    process,
                    idle: false,
                });
                start_status.set_text("Gathering");
            }
            Err(error) => start_status.set_text(&format!("Failed: {error}")),
        }
    });

    let pause_child = Arc::clone(&child);
    let pause_status = status.clone();
    pause_btn.connect_clicked(move |_| {
        let mut slot = pause_child.lock().expect("gather child mutex");
        match slot.as_mut() {
            Some(child) => {
                signal(&child.process, libc::SIGUSR1);
                child.idle = true;
                pause_status.set_text("Paused");
            }
            None => pause_status.set_text("Not gathering"),
        }
    });

    let stop_child = Arc::clone(&child);
    let stop_status = status.clone();
    stop_btn.connect_clicked(move |_| {
        let mut slot = stop_child.lock().expect("gather child mutex");
        if let Some(child) = slot.as_mut() {
            // Stop releases the input and resets the helper's route; the
            // next Start respawns, travels to the field and uses the current
            // UI settings.
            signal(&child.process, libc::SIGHUP);
            child.idle = true;
        }
        stop_status.set_text("Stopped");
    });

    // Reflect an unexpected helper exit (for example a lost Wayland socket).
    let watch_child = Arc::clone(&child);
    let watch_status = status.clone();
    glib::timeout_add_local(std::time::Duration::from_millis(700), move || {
        let mut slot = watch_child.lock().expect("gather child mutex");
        if let Some(child) = slot.as_mut()
            && let Ok(Some(_)) = child.process.try_wait()
        {
            *slot = None;
            watch_status.set_text("Helper exited");
        }
        glib::ControlFlow::Continue
    });

    page.append(&status);
    page.append(&controls);
    page.append(&options);
    (page, GatherSession { child })
}

fn number_field_step(
    label: &str,
    value: f64,
    min: f64,
    max: f64,
    step: f64,
) -> (Label, SpinButton) {
    let adjustment = Adjustment::new(value, min, max, step, step * 10.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_width_request(90);
    (Label::new(Some(label)), spin)
}

fn signal(process: &Child, signal: libc::c_int) {
    // SAFETY: kill() only sends a signal to a known child process id.
    unsafe { libc::kill(process.id() as libc::pid_t, signal) };
}

fn send_settings(process: &Child, config: &GatherConfig) -> std::result::Result<(), String> {
    // The display name is already known to the helper; only the editable
    // options need to be transferred.
    let path = GatherConfig::control_path(process.id()).map_err(|error| format!("{error:#}"))?;
    std::fs::write(&path, config.control_line())
        .map_err(|error| format!("{}: {error}", path.display()))
}

/// Ask the helper to stop instead of killing it outright: it releases the
/// pressed key and the mouse button before exiting. Only a helper that ignores
/// SIGTERM is killed as a last resort.
fn terminate(slot: &ChildSlot) {
    let Some(mut child) = slot.lock().expect("gather child mutex").take() else {
        return;
    };

    signal(&child.process, libc::SIGTERM);

    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        match child.process.try_wait() {
            Ok(Some(_)) => return,
            Ok(None) => thread::sleep(Duration::from_millis(10)),
            Err(_) => break,
        }
    }
    let _ = child.process.kill();
    let _ = child.process.wait();
}
