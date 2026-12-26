use std::{
    cell::RefCell,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::{
    Adjustment,
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, SpinButton, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use crate::core::{
    blender_shrine::{BlenderItem, BlenderShrineState, RepeatLimit, ShrineItem},
    planters::{
        AutoFull, ManualHarvestInterval, Nectar, PlanterConfig, PlanterKind, PlanterMode,
        PlanterState, TimerAction, add_timer_planter, adjust_planter_timer, timer_label,
    },
    route::FieldKind,
};
use crate::log_error;

type ConfigRef = Rc<RefCell<crate::core::config::GatherConfig>>;

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

fn save(config: &ConfigRef, account: u32) {
    let result = config.borrow().save_settings(account);
    if let Err(error) = result {
        log_error!(account, "failed to save settings: {error:#}");
    }
}

fn make_check(
    label: &str,
    value: bool,
    config: &ConfigRef,
    account: u32,
    set: impl Fn(&mut PlanterConfig, bool) + 'static,
) -> CheckButton {
    let check = CheckButton::with_label(label);
    check.set_active(value);
    check.set_halign(Start);
    let config = Rc::clone(config);
    check.connect_toggled(move |check| {
        {
            let mut current = config.borrow_mut();
            set(&mut current.planter, check.is_active());
        }
        save(&config, account);
    });
    check
}

fn make_combo(
    options: &[(&str, &str)],
    active: &str,
    config: &ConfigRef,
    account: u32,
    set: impl Fn(&mut PlanterConfig, &str) + 'static,
) -> ComboBoxText {
    let combo = ComboBoxText::new();
    for (id, label) in options {
        combo.append(Some(id), label);
    }
    combo.set_active_id(Some(active));
    let config = Rc::clone(config);
    combo.connect_changed(move |combo| {
        let Some(id) = combo.active_id() else {
            return;
        };
        {
            let mut current = config.borrow_mut();
            set(&mut current.planter, &id);
        }
        save(&config, account);
    });
    combo
}

fn make_spin(
    value: u32,
    min: u32,
    max: u32,
    step: u32,
    config: &ConfigRef,
    account: u32,
    set: impl Fn(&mut PlanterConfig, u32) + 'static,
) -> SpinButton {
    let adjustment = Adjustment::new(
        value as f64,
        min as f64,
        max as f64,
        step as f64,
        step as f64,
        0.0,
    );
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_value(value as f64);
    spin.set_width_request(80);
    let config = Rc::clone(config);
    spin.connect_value_changed(move |spin| {
        {
            let mut current = config.borrow_mut();
            set(&mut current.planter, spin.value() as u32);
        }
        save(&config, account);
    });
    spin
}

fn labeled_row(label: &str, widget: &impl IsA<gtk::Widget>) -> GtkBox {
    let row = GtkBox::new(Horizontal, 8);
    let label = Label::new(Some(label));
    label.set_halign(Start);
    label.set_width_chars(18);
    row.append(&label);
    row.append(widget);
    row
}

fn section(title: &str) -> (Frame, GtkBox) {
    let frame = Frame::builder().label(title).build();
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(6)
        .margin_top(8)
        .margin_bottom(8)
        .margin_start(8)
        .margin_end(8)
        .build();
    frame.set_child(Some(&content));
    (frame, content)
}

fn field_label(field: FieldKind) -> String {
    format!(
        "{} ({})",
        field.label(),
        short_nectar(Nectar::for_field(field))
    )
}

fn short_nectar(nectar: Nectar) -> &'static str {
    match nectar {
        Nectar::Comforting => "COM",
        Nectar::Refreshing => "REF",
        Nectar::Satisfying => "SAT",
        Nectar::Motivating => "MOT",
        Nectar::Invigorating => "INV",
    }
}

pub fn build_page(account: u32, config: ConfigRef) -> GtkBox {
    let outer = GtkBox::builder()
        .orientation(Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    let inner = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let scrolled = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .min_content_width(600)
        .build();
    scrolled.set_child(Some(&inner));
    outer.append(&scrolled);

    let initial = config.borrow().planter.clone();

    // Mode selector.
    let mode_row = GtkBox::new(Horizontal, 8);
    mode_row.append(&Label::new(Some("Planter mode")));
    let mode_options: Vec<(&str, &str)> = PlanterMode::ALL
        .iter()
        .map(|mode| {
            (
                match mode {
                    PlanterMode::Off => "0",
                    PlanterMode::Manual => "1",
                    PlanterMode::Automatic => "2",
                },
                mode.label(),
            )
        })
        .collect();
    let mode_combo = make_combo(
        &mode_options,
        &initial.mode.as_u8().to_string(),
        &config,
        account,
        |planter, raw| {
            if let Some(mode) = PlanterMode::parse(raw) {
                planter.mode = mode;
            }
        },
    );
    mode_row.append(&mode_combo);
    inner.append(&mode_row);

    // Timer panel.
    let (timer_frame, timer_box) = section("Planter Timers");
    let slots_box = GtkBox::new(Vertical, 4);
    let mut slot_labels = Vec::new();
    let mut slot_buttons = Vec::new();
    for slot_index in 0..3 {
        let row = GtkBox::new(Horizontal, 6);
        let label = Label::new(None);
        label.set_halign(Start);
        label.set_hexpand(true);
        label.set_xalign(0.0);
        row.append(&label);
        let ready = Button::with_label("Ready");
        let sub = Button::with_label("-1HR");
        let add = Button::with_label("+1HR");
        let add_clear = Button::with_label("Add");
        row.append(&ready);
        row.append(&sub);
        row.append(&add);
        row.append(&add_clear);
        slots_box.append(&row);
        slot_labels.push(label);
        slot_buttons.push(add_clear.clone());

        let refresh_slot: Rc<dyn Fn()> = {
            let config = Rc::clone(&config);
            let labels = slot_labels.clone();
            let buttons = slot_buttons.clone();
            Rc::new(move || {
                refresh_timer_ui(account, &config, &labels, &buttons);
            })
        };
        {
            let refresh = Rc::clone(&refresh_slot);
            ready.connect_clicked(move |_| {
                let mut state = PlanterState::load(account);
                adjust_planter_timer(&mut state.slots[slot_index], TimerAction::Ready, now_unix());
                if let Err(error) = state.save(account) {
                    log_error!(account, "failed to save planter timer: {error:#}");
                }
                refresh();
            });
        }
        {
            let refresh = Rc::clone(&refresh_slot);
            sub.connect_clicked(move |_| {
                let mut state = PlanterState::load(account);
                adjust_planter_timer(
                    &mut state.slots[slot_index],
                    TimerAction::SubHour,
                    now_unix(),
                );
                if let Err(error) = state.save(account) {
                    log_error!(account, "failed to save planter timer: {error:#}");
                }
                refresh();
            });
        }
        {
            let refresh = Rc::clone(&refresh_slot);
            add.connect_clicked(move |_| {
                let mut state = PlanterState::load(account);
                adjust_planter_timer(
                    &mut state.slots[slot_index],
                    TimerAction::AddHour,
                    now_unix(),
                );
                if let Err(error) = state.save(account) {
                    log_error!(account, "failed to save planter timer: {error:#}");
                }
                refresh();
            });
        }
        {
            let refresh = Rc::clone(&refresh_slot);
            let root_box = outer.clone();
            add_clear.connect_clicked(move |_| {
                let mut state = PlanterState::load(account);
                if state.slots[slot_index].is_empty() {
                    let parent = root_box.root().and_downcast::<Window>();
                    open_add_planter_dialog(
                        parent.as_ref(),
                        account,
                        slot_index,
                        Rc::clone(&refresh),
                    );
                } else {
                    state.slots[slot_index].clear();
                    if let Err(error) = state.save(account) {
                        log_error!(account, "failed to save planter timer: {error:#}");
                    }
                    refresh();
                }
            });
        }
    }
    timer_box.append(&slots_box);
    let refresh_all: Rc<dyn Fn()> = {
        let config = Rc::clone(&config);
        let labels = slot_labels.clone();
        let buttons = slot_buttons.clone();
        Rc::new(move || refresh_timer_ui(account, &config, &labels, &buttons))
    };
    refresh_all();
    {
        let refresh = Rc::clone(&refresh_all);
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            refresh();
            glib::ControlFlow::Continue
        });
    }
    inner.append(&timer_frame);
    inner.append(&build_collect_timers(account, &outer));

    // Automatic planters (Planters+).
    let (auto_frame, auto_box) = section("Automatic Planters (Planters+)");
    let max_spin = make_spin(
        initial.max_allowed_planters,
        0,
        3,
        1,
        &config,
        account,
        |planter, value| planter.max_allowed_planters = value.min(3),
    );
    auto_box.append(&labeled_row("Max planters", &max_spin));
    let harvest_spin = make_spin(
        initial.harvest_interval_hours,
        1,
        24,
        1,
        &config,
        account,
        |planter, value| planter.harvest_interval_hours = value.max(1),
    );
    auto_box.append(&labeled_row("Harvest every (hours)", &harvest_spin));
    auto_box.append(&make_check(
        "Automatic harvest interval",
        initial.automatic_harvest_interval,
        &config,
        account,
        |planter, value| planter.automatic_harvest_interval = value,
    ));
    auto_box.append(&make_check(
        "Harvest full grown",
        initial.harvest_full_grown,
        &config,
        account,
        |planter, value| planter.harvest_full_grown = value,
    ));
    auto_box.append(&make_check(
        "Only gather in planter field",
        initial.goto_planter_field,
        &config,
        account,
        |planter, value| planter.goto_planter_field = value,
    ));
    auto_box.append(&make_check(
        "Gather field nectar sipping",
        initial.gather_field_sipping,
        &config,
        account,
        |planter, value| planter.gather_field_sipping = value,
    ));
    auto_box.append(&make_check(
        "Convert full bag harvest",
        initial.convert_full_bag_harvest,
        &config,
        account,
        |planter, value| planter.convert_full_bag_harvest = value,
    ));
    auto_box.append(&make_check(
        "Gather planter loot",
        initial.gather_planter_loot,
        &config,
        account,
        |planter, value| planter.gather_planter_loot = value,
    ));

    let priority_grid = Grid::builder().column_spacing(10).row_spacing(4).build();
    priority_grid.attach(&Label::new(Some("Priority")), 0, 0, 1, 1);
    priority_grid.attach(&Label::new(Some("Min %")), 1, 0, 1, 1);
    for (index, priority) in initial.priorities.iter().enumerate() {
        let active = priority
            .map(|nectar| nectar.as_str().to_owned())
            .unwrap_or_else(|| "None".to_owned());
        let mut options = vec![("None", "None")];
        let names: Vec<(&str, &str)> = Nectar::ALL
            .iter()
            .map(|nectar| (nectar.as_str(), nectar.as_str()))
            .collect();
        options.extend(names);
        let combo = make_combo(&options, &active, &config, account, move |planter, raw| {
            planter.priorities[index] = if raw == "None" {
                None
            } else {
                Nectar::parse(raw)
            };
        });
        let spin = make_spin(
            initial.min_percent[index],
            0,
            100,
            10,
            &config,
            account,
            move |planter, value| planter.min_percent[index] = value.min(100),
        );
        priority_grid.attach(
            &Label::new(Some(&format!("{}", index + 1))),
            0,
            index as i32 + 1,
            1,
            1,
        );
        priority_grid.attach(&combo, 1, index as i32 + 1, 1, 1);
        priority_grid.attach(&spin, 2, index as i32 + 1, 1, 1);
    }
    auto_box.append(&priority_grid);

    let planter_grid = Grid::builder().column_spacing(12).row_spacing(2).build();
    for (index, kind) in PlanterKind::ALL.iter().enumerate() {
        let check = make_check(
            kind.label(),
            initial.enabled_planters[index],
            &config,
            account,
            move |planter, value| planter.enabled_planters[index] = value,
        );
        planter_grid.attach(&check, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    auto_box.append(&Label::new(Some("Allowed Planters")));
    auto_box.append(&planter_grid);

    let field_grid = Grid::builder().column_spacing(12).row_spacing(2).build();
    for (index, field) in FieldKind::ALL.iter().enumerate() {
        let check = make_check(
            &field_label(*field),
            initial.enabled_fields[index],
            &config,
            account,
            move |planter, value| planter.enabled_fields[index] = value,
        );
        field_grid.attach(&check, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    auto_box.append(&Label::new(Some("Allowed Fields")));
    auto_box.append(&field_grid);
    inner.append(&auto_frame);

    // Manual planters.
    let (manual_frame, manual_box) = section("Manual Planters");
    manual_box.append(&make_check(
        "Disable auto-harvest (hold full grown)",
        initial.manual.puff_mode_all,
        &config,
        account,
        |planter, value| planter.manual.puff_mode_all = value,
    ));
    let puff_slots = GtkBox::new(Horizontal, 8);
    puff_slots.append(&Label::new(Some("Hold slots:")));
    for slot in 0..3 {
        puff_slots.append(&make_check(
            &(slot + 1).to_string(),
            initial.manual.puff_mode[slot],
            &config,
            account,
            move |planter, value| planter.manual.puff_mode[slot] = value,
        ));
    }
    manual_box.append(&puff_slots);
    manual_box.append(&make_check(
        "Gather in planter fields",
        initial.manual.gather_all,
        &config,
        account,
        |planter, value| planter.manual.gather_all = value,
    ));
    let gather_slots = GtkBox::new(Horizontal, 8);
    gather_slots.append(&Label::new(Some("Gather slots:")));
    for slot in 0..3 {
        gather_slots.append(&make_check(
            &(slot + 1).to_string(),
            initial.manual.gather[slot],
            &config,
            account,
            move |planter, value| planter.manual.gather[slot] = value,
        ));
    }
    manual_box.append(&gather_slots);
    manual_box.append(&make_check(
        "Convert full bag harvest",
        initial.manual.convert_full_bag,
        &config,
        account,
        |planter, value| planter.manual.convert_full_bag = value,
    ));
    manual_box.append(&make_check(
        "Gather planter loot",
        initial.manual.gather_loot,
        &config,
        account,
        |planter, value| planter.manual.gather_loot = value,
    ));
    let interval_options: Vec<(&str, &str)> = ManualHarvestInterval::ALL
        .iter()
        .map(|interval| (interval.as_str(), interval.as_str()))
        .collect();
    let interval_combo = make_combo(
        &interval_options,
        initial.manual.harvest_interval.as_str(),
        &config,
        account,
        |planter, raw| {
            if let Some(interval) = ManualHarvestInterval::parse(raw) {
                planter.manual.harvest_interval = interval;
            }
        },
    );
    manual_box.append(&labeled_row("Harvest every", &interval_combo));

    let planter_options: Vec<(String, String)> =
        std::iter::once(("None".to_owned(), "None".to_owned()))
            .chain(
                PlanterKind::ALL
                    .iter()
                    .map(|kind| (kind.as_str().to_owned(), kind.label().to_owned())),
            )
            .collect();
    let field_options: Vec<(String, String)> =
        std::iter::once(("None".to_owned(), "None".to_owned()))
            .chain(
                FieldKind::ALL
                    .iter()
                    .map(|field| (field.as_str().to_owned(), field.label().to_owned())),
            )
            .collect();
    for slot in 0..3 {
        let slot_frame = Frame::builder().label(format!("Slot {}", slot + 1)).build();
        let cycles_grid = Grid::builder().column_spacing(8).row_spacing(6).build();
        for cycle_index in 0..9 {
            let cycle = initial.manual.cycles[slot][cycle_index];
            let cell = GtkBox::new(Vertical, 2);
            let cycle_label = Label::new(Some(&format!("Cycle {}", cycle_index + 1)));
            cycle_label.set_halign(Start);
            cell.append(&cycle_label);
            let planter_combo = ComboBoxText::new();
            for (id, label) in &planter_options {
                planter_combo.append(Some(id), label);
            }
            planter_combo.set_active_id(Some(
                cycle
                    .planter
                    .map(|planter| planter.as_str())
                    .unwrap_or("None"),
            ));
            {
                let config = Rc::clone(&config);
                planter_combo.connect_changed(move |combo| {
                    let Some(id) = combo.active_id() else {
                        return;
                    };
                    let value = if id == "None" {
                        None
                    } else {
                        PlanterKind::parse(&id)
                    };
                    {
                        let mut current = config.borrow_mut();
                        current.planter.manual.cycles[slot][cycle_index].planter = value;
                    }
                    save(&config, account);
                });
            }
            cell.append(&planter_combo);
            let field_combo = ComboBoxText::new();
            for (id, label) in &field_options {
                field_combo.append(Some(id), label);
            }
            field_combo.set_active_id(Some(
                cycle.field.map(|field| field.as_str()).unwrap_or("None"),
            ));
            {
                let config = Rc::clone(&config);
                field_combo.connect_changed(move |combo| {
                    let Some(id) = combo.active_id() else {
                        return;
                    };
                    let value = if id == "None" {
                        None
                    } else {
                        FieldKind::parse(&id)
                    };
                    {
                        let mut current = config.borrow_mut();
                        current.planter.manual.cycles[slot][cycle_index].field = value;
                    }
                    save(&config, account);
                });
            }
            cell.append(&field_combo);
            let extra = GtkBox::new(Horizontal, 4);
            let glitter = CheckButton::with_label("Glitter");
            glitter.set_active(cycle.glitter);
            {
                let config = Rc::clone(&config);
                glitter.connect_toggled(move |check| {
                    {
                        let mut current = config.borrow_mut();
                        current.planter.manual.cycles[slot][cycle_index].glitter =
                            check.is_active();
                    }
                    save(&config, account);
                });
            }
            extra.append(&glitter);
            let auto_full = ComboBoxText::new();
            auto_full.append(Some("Timed"), "Timed");
            auto_full.append(Some("Full"), "Full");
            auto_full.set_active_id(Some(cycle.auto_full.as_str()));
            {
                let config = Rc::clone(&config);
                auto_full.connect_changed(move |combo| {
                    let Some(id) = combo.active_id() else {
                        return;
                    };
                    if let Some(mode) = AutoFull::parse(&id) {
                        {
                            let mut current = config.borrow_mut();
                            current.planter.manual.cycles[slot][cycle_index].auto_full = mode;
                        }
                        save(&config, account);
                    }
                });
            }
            extra.append(&auto_full);
            cell.append(&extra);
            cycles_grid.attach(
                &cell,
                (cycle_index % 3) as i32,
                (cycle_index / 3) as i32,
                1,
                1,
            );
        }
        slot_frame.set_child(Some(&cycles_grid));
        manual_box.append(&slot_frame);
    }
    inner.append(&manual_frame);

    outer
}

fn build_collect_timers(account: u32, root_box: &GtkBox) -> Frame {
    let (frame, content) = section("Blender & Wind Shrine Timers");
    let mut blender_labels = Vec::new();
    let mut blender_buttons = Vec::new();
    let mut blender_rows = Vec::new();
    for _ in 0..3 {
        let (row, label, buttons) = collect_timer_row();
        content.append(&row);
        blender_labels.push(label);
        blender_buttons.push(buttons[3].clone());
        blender_rows.push(buttons);
    }
    let mut shrine_labels = Vec::new();
    let mut shrine_buttons = Vec::new();
    let mut shrine_rows = Vec::new();
    for _ in 0..2 {
        let (row, label, buttons) = collect_timer_row();
        content.append(&row);
        shrine_labels.push(label);
        shrine_buttons.push(buttons[3].clone());
        shrine_rows.push(buttons);
    }

    let refresh: Rc<dyn Fn()> = {
        let labels = blender_labels.clone();
        let buttons = blender_buttons.clone();
        let shrine_labels = shrine_labels.clone();
        let shrine_buttons = shrine_buttons.clone();
        Rc::new(move || {
            refresh_collect_ui(account, &labels, &buttons, &shrine_labels, &shrine_buttons);
        })
    };

    for (slot, row) in blender_rows.iter().enumerate() {
        let refresh_ready = Rc::clone(&refresh);
        row[0].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_ready(slot)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_ready();
        });
        let refresh_sub = Rc::clone(&refresh);
        row[1].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_adjust_amount(slot, -1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_sub();
        });
        let refresh_add = Rc::clone(&refresh);
        row[2].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_adjust_amount(slot, 1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_add();
        });
        let refresh_clear = Rc::clone(&refresh);
        let root = root_box.clone();
        row[3].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender[slot].item.is_none() {
                let parent = root.root().and_downcast::<Window>();
                open_add_blender_dialog(parent.as_ref(), account, slot, Rc::clone(&refresh_clear));
            } else {
                if state.blender_clear(slot)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Blender timer: {error:#}");
                }
                refresh_clear();
            }
        });
    }

    for (slot, row) in shrine_rows.iter().enumerate() {
        let refresh_ready = Rc::clone(&refresh);
        row[0].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_ready(slot)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_ready();
        });
        let refresh_sub = Rc::clone(&refresh);
        row[1].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_adjust_amount(slot, -1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_sub();
        });
        let refresh_add = Rc::clone(&refresh);
        row[2].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_adjust_amount(slot, 1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_add();
        });
        let refresh_clear = Rc::clone(&refresh);
        let root = root_box.clone();
        row[3].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine[slot].item.is_none() {
                let parent = root.root().and_downcast::<Window>();
                open_add_shrine_dialog(parent.as_ref(), account, slot, Rc::clone(&refresh_clear));
            } else {
                if state.shrine_clear(slot)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Wind Shrine timer: {error:#}");
                }
                refresh_clear();
            }
        });
    }

    refresh();
    glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
        refresh();
        glib::ControlFlow::Continue
    });
    frame
}

fn collect_timer_row() -> (GtkBox, Label, Vec<Button>) {
    let row = GtkBox::new(Horizontal, 6);
    let label = Label::new(None);
    label.set_halign(Start);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    row.append(&label);
    let ready = Button::with_label("Ready");
    let sub = Button::with_label("-1");
    let add = Button::with_label("+1");
    let add_clear = Button::with_label("Add");
    row.append(&ready);
    row.append(&sub);
    row.append(&add);
    row.append(&add_clear);
    (row, label, vec![ready, sub, add, add_clear])
}

fn refresh_collect_ui(
    account: u32,
    blender_labels: &[Label],
    blender_buttons: &[Button],
    shrine_labels: &[Label],
    shrine_buttons: &[Button],
) {
    let mut state = BlenderShrineState::load(account);
    let now = now_unix();
    // Derived count only affects the label; writing it from the UI could race
    // with the helper saving collection state.
    let _ = state.update_blender_count(now);
    for index in 0..3 {
        let item = state.blender[index].item;
        let text = match item {
            None => format!("Blender {}: No Item", index + 1),
            Some(item) => format!(
                "Blender {}: {} {} — {}",
                index + 1,
                item.label(),
                state.blender_amount_label(index),
                state.blender_time_label(index, now)
            ),
        };
        if let Some(label) = blender_labels.get(index) {
            label.set_text(&text);
        }
        if let Some(button) = blender_buttons.get(index) {
            button.set_label(if item.is_none() { "Add" } else { "Clear" });
        }
    }
    for index in 0..2 {
        let item = state.shrine[index].item;
        let text = match item {
            None => format!("Wind Shrine {}: No Item", index + 1),
            Some(item) => format!(
                "Wind Shrine {}: {} {} — {}",
                index + 1,
                item.label(),
                state.shrine_amount_label(index),
                state.shrine_time_label(index, now)
            ),
        };
        if let Some(label) = shrine_labels.get(index) {
            label.set_text(&text);
        }
        if let Some(button) = shrine_buttons.get(index) {
            button.set_label(if item.is_none() { "Add" } else { "Clear" });
        }
    }
}

fn open_add_blender_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title(format!("Add Blender Item to Slot {}", slot_index + 1))
        .modal(true)
        .default_width(320)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let item_combo = ComboBoxText::new();
    for item in BlenderItem::ADD_DIALOG {
        item_combo.append(Some(item.as_str()), item.label());
    }
    item_combo.set_active_id(Some(BlenderItem::ADD_DIALOG[0].as_str()));
    content.append(&labeled_row("Item", &item_combo));

    let amount = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Amount", &amount));
    let repeat = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Repeat", &repeat));
    let infinite = CheckButton::with_label("Infinite");
    {
        let repeat = repeat.clone();
        infinite.connect_toggled(move |check| repeat.set_sensitive(!check.is_active()));
    }
    content.append(&infinite);

    let error_label = Label::new(Some(""));
    error_label.set_halign(Start);
    content.append(&error_label);
    let add_button = Button::with_label(&format!("Add to Slot {}", slot_index + 1));
    content.append(&add_button);
    {
        let window = window.clone();
        let item_combo = item_combo.clone();
        let amount = amount.clone();
        let repeat = repeat.clone();
        let infinite = infinite.clone();
        let error_label = error_label.clone();
        add_button.connect_clicked(move |_| {
            let Some(item) = item_combo
                .active_id()
                .and_then(|id| BlenderItem::parse(&id))
            else {
                error_label.set_text("Choose an item");
                return;
            };
            let index = if infinite.is_active() {
                RepeatLimit::Infinite
            } else {
                RepeatLimit::Count(repeat.value() as u32)
            };
            let mut state = BlenderShrineState::load(account);
            if !state.add_blender_slot(slot_index, item, amount.value() as u32, index) {
                error_label.set_text("Could not add item");
                return;
            }
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save Blender timer: {error:#}");
                error_label.set_text("Could not save timer");
                return;
            }
            refresh();
            window.close();
        });
    }
    window.set_child(Some(&content));
    window.present();
}

fn open_add_shrine_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title(format!("Add Wind Shrine Item to Slot {}", slot_index + 1))
        .modal(true)
        .default_width(320)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let item_combo = ComboBoxText::new();
    for item in ShrineItem::ALL {
        item_combo.append(Some(item.as_str()), item.label());
    }
    item_combo.set_active_id(Some(ShrineItem::ALL[0].as_str()));
    content.append(&labeled_row("Item", &item_combo));

    let amount = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Amount", &amount));
    let repeat = spin_with_default(1.0, 1.0, 999.0);
    content.append(&labeled_row("Repeat", &repeat));
    let infinite = CheckButton::with_label("Infinite");
    {
        let repeat = repeat.clone();
        infinite.connect_toggled(move |check| repeat.set_sensitive(!check.is_active()));
    }
    content.append(&infinite);

    let error_label = Label::new(Some(""));
    error_label.set_halign(Start);
    content.append(&error_label);
    let add_button = Button::with_label(&format!("Add to Slot {}", slot_index + 1));
    content.append(&add_button);
    {
        let window = window.clone();
        let item_combo = item_combo.clone();
        let amount = amount.clone();
        let repeat = repeat.clone();
        let infinite = infinite.clone();
        let error_label = error_label.clone();
        add_button.connect_clicked(move |_| {
            let Some(item) = item_combo.active_id().and_then(|id| ShrineItem::parse(&id)) else {
                error_label.set_text("Choose an item");
                return;
            };
            let index = if infinite.is_active() {
                RepeatLimit::Infinite
            } else {
                RepeatLimit::Count(repeat.value() as u32)
            };
            let mut state = BlenderShrineState::load(account);
            if !state.add_shrine_slot(slot_index, item, amount.value() as u32, index) {
                error_label.set_text("Could not add item");
                return;
            }
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
                error_label.set_text("Could not save timer");
                return;
            }
            refresh();
            window.close();
        });
    }
    window.set_child(Some(&content));
    window.present();
}

fn refresh_timer_ui(account: u32, config: &ConfigRef, labels: &[Label], buttons: &[Button]) {
    let state = PlanterState::load(account);
    let manual = config.borrow().planter.mode == PlanterMode::Manual;
    let now = now_unix();
    for index in 0..3 {
        let slot = &state.slots[index];
        let text = if slot.is_empty() {
            format!("Slot {}: Empty", index + 1)
        } else {
            format!(
                "Slot {}: {} / {} / {} — {}",
                index + 1,
                slot.name.map(|name| name.label()).unwrap_or("None"),
                slot.field.map(|field| field.label()).unwrap_or("None"),
                slot.nectar.map(|nectar| nectar.as_str()).unwrap_or("None"),
                timer_label(slot, now, manual)
            )
        };
        if let Some(label) = labels.get(index) {
            label.set_text(&text);
        }
        if let Some(button) = buttons.get(index) {
            button.set_label(if slot.is_empty() { "Add" } else { "Clear" });
        }
    }
}

fn open_add_planter_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title(format!("Add Planter to Slot {}", slot_index + 1))
        .modal(true)
        .default_width(320)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let field_combo = ComboBoxText::new();
    for field in FieldKind::ALL {
        field_combo.append(Some(field.as_str()), &field_label(field));
    }
    field_combo.set_active_id(Some(FieldKind::ALL[0].as_str()));
    content.append(&labeled_row("Field", &field_combo));

    let planter_combo = ComboBoxText::new();
    for kind in PlanterKind::ALL {
        planter_combo.append(Some(kind.as_str()), kind.label());
    }
    planter_combo.set_active_id(Some(PlanterKind::ALL[0].as_str()));
    content.append(&labeled_row("Planter", &planter_combo));

    let time_row = GtkBox::new(Horizontal, 4);
    let hours = spin_with_default(0.0, 0.0, 23.0);
    let mins = spin_with_default(0.0, 0.0, 59.0);
    let secs = spin_with_default(0.0, 0.0, 59.0);
    time_row.append(&Label::new(Some("Harvest in")));
    time_row.append(&hours);
    time_row.append(&Label::new(Some("h")));
    time_row.append(&mins);
    time_row.append(&Label::new(Some("m")));
    time_row.append(&secs);
    time_row.append(&Label::new(Some("s")));
    content.append(&time_row);

    let error_label = Label::new(Some(""));
    error_label.set_halign(Start);
    content.append(&error_label);

    let add_button = Button::with_label(&format!("Add to Slot {}", slot_index + 1));
    content.append(&add_button);
    {
        let window = window.clone();
        let field_combo = field_combo.clone();
        let planter_combo = planter_combo.clone();
        let hours = hours.clone();
        let mins = mins.clone();
        let secs = secs.clone();
        let error_label = error_label.clone();
        add_button.connect_clicked(move |_| {
            let field = field_combo.active_id().and_then(|id| FieldKind::parse(&id));
            let planter = planter_combo
                .active_id()
                .and_then(|id| PlanterKind::parse(&id));
            let (Some(field), Some(planter)) = (field, planter) else {
                error_label.set_text("Choose a field and planter");
                return;
            };
            let interval =
                hours.value() as i64 * 3600 + mins.value() as i64 * 60 + secs.value() as i64;
            let mut state = PlanterState::load(account);
            if !add_timer_planter(&mut state, slot_index, field, planter, interval, now_unix()) {
                error_label.set_text("That field or planter is already used in another slot");
                return;
            }
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save planter timer: {error:#}");
                error_label.set_text("Could not save timer");
                return;
            }
            refresh();
            window.close();
        });
    }
    window.set_child(Some(&content));
    window.present();
}

fn spin_with_default(value: f64, min: f64, max: f64) -> SpinButton {
    let adjustment = Adjustment::new(value, min, max, 1.0, 5.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_value(value);
    spin.set_width_request(60);
    spin
}
