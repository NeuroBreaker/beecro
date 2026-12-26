use std::{cell::RefCell, rc::Rc};

use gtk::{
    Adjustment,
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, SpinButton,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, labeled_row, section};
use crate::core::{
    planters::{AutoFull, ManualHarvestInterval, Nectar, PlanterConfig, PlanterKind, PlanterMode},
    route::FieldKind,
};
use crate::log_error;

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

pub fn build_page(
    account: u32,
    config: ConfigRef,
    timer_window: Rc<RefCell<Option<gtk::Window>>>,
) -> GtkBox {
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

    let timers_button = Button::with_label("Show Timers (F5)");
    {
        let config = Rc::clone(&config);
        let root = outer.clone();
        let timer_window = Rc::clone(&timer_window);
        timers_button.connect_clicked(move |_| {
            let parent = root.root().and_downcast::<gtk::Window>();
            super::timers::toggle_timer_window(
                parent.as_ref(),
                account,
                Rc::clone(&config),
                &timer_window,
            );
        });
    }
    inner.append(&timers_button);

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
