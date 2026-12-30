use crate::core::config::{FieldSlot, GatherConfig};
use crate::core::ipc::focus_game;
use crate::core::launch::{close_all_sways, run_box, saved_display, saved_socket};
use crate::core::patterns::{PatternKind, PatternOptions, PatternSize};
use crate::core::route::{
    FieldKind, MoveMethod, ReturnMethod, RotateDirection, SprinklerKind, SprinklerLocation,
};
use crate::log_error;
use gtk::{
    Adjustment,
    Align::{Center, Start},
    Box as GtkBox, Button, CheckButton, ComboBoxText, Grid, Label,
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

#[derive(Clone)]
struct SlotUi {
    index: usize,
    updating: Rc<Cell<bool>>,
    field: ComboBoxText,
    pattern: ComboBoxText,
    size: ComboBoxText,
    reps: SpinButton,
    facing_corner: CheckButton,
    invert_fb: CheckButton,
    invert_lr: CheckButton,
    drift_comp: CheckButton,
    rotate_direction: ComboBoxText,
    rotate_turns: SpinButton,
    until_mins: SpinButton,
    full_percent: SpinButton,
    return_method: ComboBoxText,
    sprinkler_location: ComboBoxText,
    sprinkler_distance: SpinButton,
    save_btn: Button,
    copy_btn: Button,
    paste_btn: Button,
    reset_btn: Button,
}

impl SlotUi {
    fn write(&self, slot: &FieldSlot) {
        let was_updating = self.updating.replace(true);
        let field_id = slot.field.map(|field| field.as_str()).unwrap_or("None");
        self.field.set_active_id(Some(field_id));
        self.pattern.set_active_id(Some(slot.pattern.as_str()));
        self.size
            .set_active_id(Some(slot.pattern_options.size.as_str()));
        self.reps.set_value(slot.pattern_options.reps as f64);
        self.facing_corner
            .set_active(slot.pattern_options.facing_corner);
        self.invert_fb.set_active(slot.pattern_options.invert_fb);
        self.invert_lr.set_active(slot.pattern_options.invert_lr);
        self.drift_comp.set_active(slot.drift_comp);
        self.rotate_direction
            .set_active_id(Some(slot.rotate_direction.as_str()));
        self.rotate_turns.set_value(slot.rotate_turns as f64);
        self.until_mins.set_value(slot.until_mins as f64);
        self.full_percent.set_value(slot.full_percent as f64);
        self.return_method
            .set_active_id(Some(slot.return_method.as_str()));
        self.sprinkler_location
            .set_active_id(Some(slot.sprinkler_location.as_str()));
        self.sprinkler_distance
            .set_value(slot.sprinkler_distance as f64);
        self.set_controls_sensitive(slot.field.is_some());
        self.updating.set(was_updating);
    }

    fn read(&self) -> FieldSlot {
        let field = self
            .field
            .active_id()
            .filter(|id| !id.eq_ignore_ascii_case("none"))
            .and_then(|id| FieldKind::parse(&id));
        FieldSlot {
            field,
            pattern: self
                .pattern
                .active_id()
                .and_then(|id| PatternKind::parse(&id))
                .unwrap_or_default(),
            pattern_options: PatternOptions {
                size: self
                    .size
                    .active_id()
                    .and_then(|id| PatternSize::parse(&id))
                    .unwrap_or_default(),
                reps: self.reps.value().round().clamp(1.0, 9.0) as u32,
                facing_corner: self.facing_corner.is_active(),
                invert_fb: self.invert_fb.is_active(),
                invert_lr: self.invert_lr.is_active(),
            },
            until_mins: self.until_mins.value().round().clamp(1.0, 9_999.0) as u32,
            full_percent: self.full_percent.value().round().clamp(1.0, 100.0) as u32,
            return_method: self
                .return_method
                .active_id()
                .and_then(|id| ReturnMethod::parse(&id))
                .unwrap_or_default(),
            sprinkler_location: self
                .sprinkler_location
                .active_id()
                .and_then(|id| SprinklerLocation::parse(&id))
                .unwrap_or_default(),
            sprinkler_distance: self.sprinkler_distance.value().round().clamp(1.0, 10.0) as u32,
            rotate_direction: self
                .rotate_direction
                .active_id()
                .and_then(|id| RotateDirection::parse(&id))
                .unwrap_or_default(),
            rotate_turns: self.rotate_turns.value().round().clamp(1.0, 4.0) as u8,
            drift_comp: self.drift_comp.is_active(),
        }
    }

    fn set_controls_sensitive(&self, active: bool) {
        for widget in [
            &self.pattern,
            &self.size,
            &self.rotate_direction,
            &self.return_method,
            &self.sprinkler_location,
        ] {
            widget.set_sensitive(active);
        }
        for widget in [
            &self.reps,
            &self.rotate_turns,
            &self.until_mins,
            &self.full_percent,
            &self.sprinkler_distance,
        ] {
            widget.set_sensitive(active);
        }
        for widget in [
            &self.facing_corner,
            &self.invert_fb,
            &self.invert_lr,
            &self.drift_comp,
        ] {
            widget.set_sensitive(active);
        }
        for widget in [
            &self.save_btn,
            &self.copy_btn,
            &self.paste_btn,
            &self.reset_btn,
        ] {
            widget.set_sensitive(active);
        }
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
        .spacing(12)
        .halign(Start)
        .valign(Start)
        .margin_top(18)
        .margin_start(18)
        .margin_end(18)
        .margin_bottom(18)
        .vexpand(true)
        .build();

    let status = Label::new(Some("Stopped"));
    status.set_halign(Start);

    let start_btn = Button::with_label("Start");
    let pause_btn = Button::with_label("Pause");
    let stop_btn = Button::with_label("Stop");
    let connect_btn = Button::with_label("Connect");
    let close_all_btn = Button::with_label("Close all");

    let controls = GtkBox::new(Horizontal, 12);
    controls.append(&start_btn);
    controls.append(&pause_btn);
    controls.append(&stop_btn);
    controls.append(&connect_btn);
    controls.append(&close_all_btn);

    let initial = config.borrow().clone();

    // Global gather settings that Natro Macro keeps outside the field grid.
    let move_method_label = Label::new(Some("Move method"));
    let move_method = ComboBoxText::new();
    for method in MoveMethod::ALL {
        move_method.append(Some(method.as_str()), method.label());
    }
    move_method.set_active_id(Some(initial.move_method.as_str()));

    let sprinkler_label = Label::new(Some("Sprinkler type"));
    let sprinkler = ComboBoxText::new();
    for kind in SprinklerKind::ALL {
        sprinkler.append(Some(kind.as_str()), kind.label());
    }
    sprinkler.set_active_id(Some(initial.sprinkler.as_str()));

    let general = Grid::builder().column_spacing(10).row_spacing(6).build();
    general.attach(&move_method_label, 0, 0, 1, 1);
    general.attach(&move_method, 1, 0, 1, 1);
    general.attach(&sprinkler_label, 2, 0, 1, 1);
    general.attach(&sprinkler, 3, 0, 1, 1);

    // Natro Macro's Gather tab: three field rotation rows grouped into
    // Gathering / Pattern / Until / Sprinkler columns.
    let grid = Grid::builder().column_spacing(8).row_spacing(4).build();
    for (text, column, width) in [
        ("Gathering", 1, 2),
        ("Pattern", 3, 5),
        ("Until", 8, 3),
        ("Sprinkler", 11, 2),
    ] {
        let label = Label::new(None);
        label.set_markup(&format!("<b>{text}</b>"));
        label.set_halign(Center);
        grid.attach(&label, column, 0, width, 1);
    }
    for (text, column) in [
        ("", 0),
        ("Field", 1),
        ("", 2),
        ("Shape", 3),
        ("Size", 4),
        ("Width", 5),
        ("Invert", 6),
        ("Rotate Camera", 7),
        ("Mins", 8),
        ("Pack%", 9),
        ("To Hive By", 10),
        ("Location", 11),
        ("Distance", 12),
    ] {
        let label = Label::new(Some(text));
        label.set_halign(Center);
        grid.attach(&label, column, 1, 1, 1);
    }

    let mut slots: Vec<SlotUi> = Vec::with_capacity(3);
    for index in 0..3 {
        let field = ComboBoxText::new();
        if index > 0 {
            field.append(Some("None"), "None");
        }
        for kind in FieldKind::ALL {
            field.append(Some(kind.as_str()), kind.label());
        }
        field.set_size_request(118, -1);

        let pattern = ComboBoxText::new();
        for kind in PatternKind::ALL {
            pattern.append(Some(kind.as_str()), kind.label());
        }
        pattern.set_size_request(118, -1);

        let size = ComboBoxText::new();
        for pattern_size in PatternSize::ALL {
            size.append(Some(pattern_size.as_str()), pattern_size.label());
        }
        size.set_size_request(54, -1);

        let reps = spin_field(3.0, 1.0, 9.0, 1.0, 50);
        let facing_corner = CheckButton::with_label("Facing corner");
        let invert_fb = CheckButton::with_label("F/B");
        let invert_lr = CheckButton::with_label("L/R");
        let drift_comp = CheckButton::with_label("Drift Comp");
        drift_comp.set_tooltip_text(Some(
            "Re-align to the Supreme Saturator after each pattern cycle",
        ));

        let rotate_direction = ComboBoxText::new();
        for direction in RotateDirection::ALL {
            rotate_direction.append(Some(direction.as_str()), direction.label());
        }
        rotate_direction.set_size_request(74, -1);
        let rotate_turns = spin_field(1.0, 1.0, 4.0, 1.0, 46);

        let until_mins = spin_field(10.0, 1.0, 9_999.0, 1.0, 62);
        let full_percent = spin_field(95.0, 1.0, 100.0, 5.0, 58);

        let return_method = ComboBoxText::new();
        for method in ReturnMethod::ALL {
            return_method.append(Some(method.as_str()), method.label());
        }
        return_method.set_size_request(78, -1);

        let sprinkler_location = ComboBoxText::new();
        for location in SprinklerLocation::ALL {
            sprinkler_location.append(Some(location.as_str()), location.label());
        }
        sprinkler_location.set_size_request(104, -1);
        let sprinkler_distance = spin_field(10.0, 1.0, 10.0, 1.0, 50);

        let save_btn = Button::with_label("Save");
        save_btn.set_tooltip_text(Some("Save these settings as the default for this field"));
        let copy_btn = Button::with_label("Copy");
        copy_btn.set_tooltip_text(Some("Copy this row to the clipboard"));
        let paste_btn = Button::with_label("Paste");
        paste_btn.set_tooltip_text(Some("Paste a row from the clipboard"));
        let reset_btn = Button::with_label("Reset");
        reset_btn.set_tooltip_text(Some("Restore Natro defaults for this field"));

        let slot = SlotUi {
            index,
            updating: Rc::new(Cell::new(false)),
            field,
            pattern,
            size,
            reps,
            facing_corner,
            invert_fb,
            invert_lr,
            drift_comp,
            rotate_direction,
            rotate_turns,
            until_mins,
            full_percent,
            return_method,
            sprinkler_location,
            sprinkler_distance,
            save_btn,
            copy_btn,
            paste_btn,
            reset_btn,
        };
        slot.write(&initial.rotation[index]);

        let row = index as i32 + 2;
        let row_label = Label::new(Some(&format!("{}:", index + 1)));
        row_label.set_halign(Start);
        grid.attach(&row_label, 0, row, 1, 1);
        grid.attach(&slot.field, 1, row, 1, 1);

        let action_box = GtkBox::new(Vertical, 3);
        let buttons = GtkBox::new(Horizontal, 3);
        for button in [
            &slot.save_btn,
            &slot.copy_btn,
            &slot.paste_btn,
            &slot.reset_btn,
        ] {
            button.set_size_request(46, -1);
            buttons.append(button);
        }
        action_box.append(&buttons);
        action_box.append(&slot.drift_comp);
        grid.attach(&action_box, 2, row, 1, 1);

        grid.attach(&slot.pattern, 3, row, 1, 1);
        grid.attach(&slot.size, 4, row, 1, 1);
        grid.attach(&slot.reps, 5, row, 1, 1);

        let invert_box = GtkBox::new(Vertical, 1);
        invert_box.append(&slot.invert_fb);
        invert_box.append(&slot.invert_lr);
        invert_box.append(&slot.facing_corner);
        grid.attach(&invert_box, 6, row, 1, 1);

        let rotate_box = GtkBox::new(Horizontal, 4);
        rotate_box.append(&slot.rotate_direction);
        rotate_box.append(&slot.rotate_turns);
        grid.attach(&rotate_box, 7, row, 1, 1);

        let until_box = GtkBox::new(Horizontal, 4);
        until_box.append(&slot.until_mins);
        until_box.append(&slot.full_percent);
        grid.attach(&until_box, 8, row, 2, 1);

        grid.attach(&slot.return_method, 10, row, 1, 1);

        let sprinkler_box = GtkBox::new(Horizontal, 4);
        sprinkler_box.append(&slot.sprinkler_location);
        sprinkler_box.append(&slot.sprinkler_distance);
        grid.attach(&sprinkler_box, 11, row, 2, 1);

        slots.push(slot);
    }

    let collect: Rc<dyn Fn() -> GatherConfig> = {
        let config = Rc::clone(&config);
        let base_speed = Rc::clone(&base_speed);
        let sensitivity = Rc::clone(&sensitivity);
        let slots = slots.clone();
        let move_method = move_method.clone();
        let sprinkler = sprinkler.clone();
        Rc::new(move || {
            let rotation = [slots[0].read(), slots[1].read(), slots[2].read()];
            let current = config.borrow();
            let planter = current.planter.clone();
            let mut boost = current.boost.clone();
            let disk = GatherConfig::load_settings(account);
            if let Some(disk) = &disk {
                boost.copy_runtime_from(&disk.boost);
            }
            let collect_cfg = disk
                .as_ref()
                .map(|disk| disk.collect.clone())
                .unwrap_or_else(|| current.collect.clone());
            let status_cfg = disk
                .as_ref()
                .map(|disk| disk.status.clone())
                .unwrap_or_else(|| current.status.clone());
            let current_slot = {
                let slot = current.current_slot.min(2) as usize;
                if rotation[slot].field.is_some() {
                    slot as u8
                } else {
                    0
                }
            };
            let custom_defaults = current.custom_field_defaults.clone();
            let hive_slot = current.hive_slot;
            let hive_bees = current.hive_bees;
            let ocr_enabled = current.ocr_enabled;
            let ocr_interval_ms = current.ocr_interval_ms;
            drop(current);
            GatherConfig::new(
                account,
                String::new(),
                base_speed.get(),
                rotation[0].pattern,
            )
            .with_planter(planter)
            .with_boost(boost)
            .with_collect(collect_cfg)
            .with_status(status_cfg)
            .with_custom_field_defaults(custom_defaults)
            .with_move_method(
                move_method
                    .active_id()
                    .and_then(|id| MoveMethod::parse(&id))
                    .unwrap_or_default(),
            )
            .with_hive_bees(hive_bees)
            .with_sprinkler(
                sprinkler
                    .active_id()
                    .and_then(|id| SprinklerKind::parse(&id))
                    .unwrap_or_default(),
            )
            .with_sensitivity(sensitivity.get())
            .with_hive_slot(hive_slot)
            .with_ocr(ocr_enabled, ocr_interval_ms, rotation[0].full_percent)
            .with_rotation(rotation, current_slot)
        })
    };

    let persist: Rc<dyn Fn()> = {
        let config = Rc::clone(&config);
        let collect = Rc::clone(&collect);
        Rc::new(move || {
            let settings = collect();
            *config.borrow_mut() = settings.clone();
            if let Err(error) = settings.save_settings(account) {
                log_error!(account, "failed to save settings: {error:#}");
            }
        })
    };

    for slot in slots.clone() {
        let slot_for_change = slot.clone();
        let config_for_change = Rc::clone(&config);
        let persist_for_change = Rc::clone(&persist);
        slot.field.connect_changed(move |combo| {
            if slot_for_change.updating.get() {
                return;
            }
            let field = combo
                .active_id()
                .filter(|id| !id.eq_ignore_ascii_case("none"))
                .and_then(|id| FieldKind::parse(&id));
            let replacement = match field {
                Some(field) => {
                    let defaults = config_for_change.borrow().field_defaults(field);
                    FieldSlot::from_defaults(Some(field), defaults)
                }
                None => FieldSlot::empty(),
            };
            slot_for_change.write(&replacement);
            persist_for_change();
        });

        for combo in [
            &slot.pattern,
            &slot.size,
            &slot.rotate_direction,
            &slot.return_method,
            &slot.sprinkler_location,
        ] {
            let persist = Rc::clone(&persist);
            let updating = Rc::clone(&slot.updating);
            combo.connect_changed(move |_| {
                if !updating.get() {
                    persist();
                }
            });
        }
        for spin in [
            &slot.reps,
            &slot.rotate_turns,
            &slot.until_mins,
            &slot.full_percent,
            &slot.sprinkler_distance,
        ] {
            let persist = Rc::clone(&persist);
            let updating = Rc::clone(&slot.updating);
            spin.connect_value_changed(move |_| {
                if !updating.get() {
                    persist();
                }
            });
        }
        for check in [
            &slot.facing_corner,
            &slot.invert_fb,
            &slot.invert_lr,
            &slot.drift_comp,
        ] {
            let persist = Rc::clone(&persist);
            let updating = Rc::clone(&slot.updating);
            check.connect_toggled(move |_| {
                if !updating.get() {
                    persist();
                }
            });
        }

        let slot_for_save = slot.clone();
        let config_for_save = Rc::clone(&config);
        let persist_for_save = Rc::clone(&persist);
        slot.save_btn.connect_clicked(move |_| {
            let current = slot_for_save.read();
            if let (Some(field), Some(defaults)) = (current.field, current.as_defaults()) {
                config_for_save
                    .borrow_mut()
                    .custom_field_defaults
                    .insert(field, defaults);
                persist_for_save();
            }
        });

        let slot_for_reset = slot.clone();
        let config_for_reset = Rc::clone(&config);
        let persist_for_reset = Rc::clone(&persist);
        slot.reset_btn.connect_clicked(move |_| {
            let Some(field) = slot_for_reset.read().field else {
                return;
            };
            config_for_reset
                .borrow_mut()
                .custom_field_defaults
                .remove(&field);
            let defaults = config_for_reset.borrow().field_defaults(field);
            slot_for_reset.write(&FieldSlot::from_defaults(Some(field), defaults));
            persist_for_reset();
        });

        let slot_for_copy = slot.clone();
        slot.copy_btn.connect_clicked(move |_| {
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(&slot_for_copy.read().encode());
            }
        });

        let slot_for_paste = slot.clone();
        let persist_for_paste = Rc::clone(&persist);
        slot.paste_btn.connect_clicked(move |_| {
            let Some(display) = gtk::gdk::Display::default() else {
                return;
            };
            let slot = slot_for_paste.clone();
            let persist = Rc::clone(&persist_for_paste);
            display
                .clipboard()
                .read_text_async(None::<&gtk::gio::Cancellable>, move |result| {
                    let Ok(Some(text)) = result else {
                        return;
                    };
                    match FieldSlot::decode(text.trim()) {
                        Ok(mut pasted) => {
                            if slot.index == 0 && pasted.field.is_none() {
                                pasted.field = Some(FieldKind::default());
                            }
                            slot.write(&pasted);
                            persist();
                        }
                        Err(error) => {
                            log_error!(account, "could not paste gather settings: {error:#}");
                        }
                    }
                });
        });
    }

    for combo in [&move_method, &sprinkler] {
        let persist = Rc::clone(&persist);
        combo.connect_changed(move |_| persist());
    }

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

    let close_all_status = status.clone();
    close_all_btn.connect_clicked(move |_| match close_all_sways() {
        Ok(closed) => close_all_status.set_text(&format!("Closed {closed} sway session(s)")),
        Err(error) => {
            log_error!(account, "failed to close sway sessions: {error:#}");
            close_all_status.set_text("Close all failed");
        }
    });

    // Start spawns a separate helper process. It connects to the nested
    // Wayland display directly, so neither GTK nor the main process have to
    // know anything about virtual devices.
    let start_child = Arc::clone(&child);
    let start_status = status.clone();
    let collect_for_start = Rc::clone(&collect);
    start_btn.connect_clicked(move |_| {
        let settings = collect_for_start();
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
    page.append(&general);
    page.append(&grid);
    (page, GatherSession { child })
}

fn spin_field(value: f64, min: f64, max: f64, step: f64, width: i32) -> SpinButton {
    let adjustment = Adjustment::new(value, min, max, step, step * 5.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_width_request(width);
    spin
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
