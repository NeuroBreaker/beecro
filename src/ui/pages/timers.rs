use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Align::Start,
    Box as GtkBox, Button, ComboBoxText, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{
    ConfigRef, boost::open_add_shrine_dialog, collect::open_add_blender_dialog, labeled_row,
    now_unix, section, spin_with_default,
};
use crate::core::{
    blender_shrine::{BlenderItem, BlenderShrineState, ShrineItem},
    planters::{
        PlanterMode, PlanterState, TimerAction, add_timer_planter, adjust_planter_timer,
        timer_label,
    },
    route::FieldKind,
};
use crate::log_error;

pub fn toggle_timer_window(
    parent: Option<&impl IsA<Window>>,
    account: u32,
    config: ConfigRef,
    slot: &Rc<RefCell<Option<Window>>>,
) {
    let existing = slot.borrow().clone();
    if let Some(window) = existing {
        *slot.borrow_mut() = None;
        window.close();
        return;
    }

    let window = Window::builder()
        .title("Timers Revision 4.0")
        .default_width(760)
        .default_height(460)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .build();
    let scrolled = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .build();
    scrolled.set_child(Some(&content));
    window.set_child(Some(&scrolled));

    // Planter timers.
    let (planter_frame, planter_box) = section("Planter Timers");
    let mut planter_labels = Vec::new();
    let mut planter_buttons = Vec::new();
    let mut planter_rows = Vec::new();
    for _ in 0..3 {
        let (row, label, buttons) = timer_row(&["Ready", "-1HR", "+1HR", "Add"]);
        planter_box.append(&row);
        planter_labels.push(label);
        planter_buttons.push(buttons[3].clone());
        planter_rows.push(buttons);
    }
    content.append(&planter_frame);

    // Blender timers.
    let (blender_frame, blender_box) = section("Blender Timers");
    let mut blender_labels = Vec::new();
    let mut blender_buttons = Vec::new();
    let mut blender_rows = Vec::new();
    for _ in 0..3 {
        let (row, label, buttons) = timer_row(&["Ready", "-1", "+1", "Add"]);
        blender_box.append(&row);
        blender_labels.push(label);
        blender_buttons.push(buttons[3].clone());
        blender_rows.push(buttons);
    }
    content.append(&blender_frame);

    // Wind Shrine timers.
    let (shrine_frame, shrine_box) = section("Wind Shrine Timers");
    let mut shrine_labels = Vec::new();
    let mut shrine_buttons = Vec::new();
    let mut shrine_rows = Vec::new();
    for _ in 0..2 {
        let (row, label, buttons) = timer_row(&["Ready", "-1", "+1", "Add"]);
        shrine_box.append(&row);
        shrine_labels.push(label);
        shrine_buttons.push(buttons[3].clone());
        shrine_rows.push(buttons);
    }
    content.append(&shrine_frame);

    // Natro's timer window also shows monster timers and honey stats.
    let (monster_frame, monster_box) = section("Next Monsters");
    for label in ["Next King: —", "Next Tunnel Bear: —", "Next Werewolf: —"] {
        monster_box.append(&Label::new(Some(label)));
    }
    content.append(&monster_frame);
    let (stats_frame, stats_box) = section("Honey Stats");
    for label in ["Per Hour: —", "Session: —", "Reset: —"] {
        stats_box.append(&Label::new(Some(label)));
    }
    content.append(&stats_frame);

    let refresh: Rc<dyn Fn()> = {
        let config = Rc::clone(&config);
        let planter_labels = planter_labels.clone();
        let planter_buttons = planter_buttons.clone();
        let blender_labels = blender_labels.clone();
        let blender_buttons = blender_buttons.clone();
        let shrine_labels = shrine_labels.clone();
        let shrine_buttons = shrine_buttons.clone();
        Rc::new(move || {
            refresh_planter_ui(account, &config, &planter_labels, &planter_buttons);
            refresh_blender_ui(account, &blender_labels, &blender_buttons);
            refresh_shrine_ui(account, &shrine_labels, &shrine_buttons);
        })
    };

    for (slot_index, row) in planter_rows.iter().enumerate() {
        let refresh_ready = Rc::clone(&refresh);
        row[0].connect_clicked(move |_| {
            let mut state = PlanterState::load(account);
            adjust_planter_timer(&mut state.slots[slot_index], TimerAction::Ready, now_unix());
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save planter timer: {error:#}");
            }
            refresh_ready();
        });
        let refresh_sub = Rc::clone(&refresh);
        row[1].connect_clicked(move |_| {
            let mut state = PlanterState::load(account);
            adjust_planter_timer(
                &mut state.slots[slot_index],
                TimerAction::SubHour,
                now_unix(),
            );
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save planter timer: {error:#}");
            }
            refresh_sub();
        });
        let refresh_add = Rc::clone(&refresh);
        row[2].connect_clicked(move |_| {
            let mut state = PlanterState::load(account);
            adjust_planter_timer(
                &mut state.slots[slot_index],
                TimerAction::AddHour,
                now_unix(),
            );
            if let Err(error) = state.save(account) {
                log_error!(account, "failed to save planter timer: {error:#}");
            }
            refresh_add();
        });
        let refresh_clear = Rc::clone(&refresh);
        let dialog_parent = window.clone();
        row[3].connect_clicked(move |_| {
            let mut state = PlanterState::load(account);
            if state.slots[slot_index].is_empty() {
                open_add_planter_dialog(
                    Some(&dialog_parent),
                    account,
                    slot_index,
                    Rc::clone(&refresh_clear),
                );
            } else {
                state.slots[slot_index].clear();
                if let Err(error) = state.save(account) {
                    log_error!(account, "failed to save planter timer: {error:#}");
                }
                refresh_clear();
            }
        });
    }

    for (slot_index, row) in blender_rows.iter().enumerate() {
        let refresh_ready = Rc::clone(&refresh);
        row[0].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_ready(slot_index)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_ready();
        });
        let refresh_sub = Rc::clone(&refresh);
        row[1].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_adjust_amount(slot_index, -1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_sub();
        });
        let refresh_add = Rc::clone(&refresh);
        row[2].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender_adjust_amount(slot_index, 1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Blender timer: {error:#}");
            }
            refresh_add();
        });
        let refresh_clear = Rc::clone(&refresh);
        let dialog_parent = window.clone();
        row[3].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender[slot_index].item.is_none() {
                open_add_blender_dialog(
                    Some(&dialog_parent),
                    account,
                    slot_index,
                    Rc::clone(&refresh_clear),
                    &BlenderItem::ADD_DIALOG,
                );
            } else {
                if state.blender_clear(slot_index)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Blender timer: {error:#}");
                }
                refresh_clear();
            }
        });
    }

    for (slot_index, row) in shrine_rows.iter().enumerate() {
        let refresh_ready = Rc::clone(&refresh);
        row[0].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_ready(slot_index)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_ready();
        });
        let refresh_sub = Rc::clone(&refresh);
        row[1].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_adjust_amount(slot_index, -1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_sub();
        });
        let refresh_add = Rc::clone(&refresh);
        row[2].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine_adjust_amount(slot_index, 1)
                && let Err(error) = state.save(account)
            {
                log_error!(account, "failed to save Wind Shrine timer: {error:#}");
            }
            refresh_add();
        });
        let refresh_clear = Rc::clone(&refresh);
        let dialog_parent = window.clone();
        row[3].connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.shrine[slot_index].item.is_none() {
                open_add_shrine_dialog(
                    Some(&dialog_parent),
                    account,
                    slot_index,
                    Rc::clone(&refresh_clear),
                    &ShrineItem::ALL,
                );
            } else {
                if state.shrine_clear(slot_index)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Wind Shrine timer: {error:#}");
                }
                refresh_clear();
            }
        });
    }

    refresh();
    let closed = Rc::new(Cell::new(false));
    {
        let closed = Rc::clone(&closed);
        let refresh = Rc::clone(&refresh);
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            if closed.get() {
                return glib::ControlFlow::Break;
            }
            refresh();
            glib::ControlFlow::Continue
        });
    }
    {
        let closed = Rc::clone(&closed);
        let slot = Rc::clone(slot);
        window.connect_close_request(move |_| {
            closed.set(true);
            *slot.borrow_mut() = None;
            glib::Propagation::Proceed
        });
    }

    *slot.borrow_mut() = Some(window.clone());
    window.present();
}

fn timer_row(labels: &[&str]) -> (GtkBox, Label, Vec<Button>) {
    let row = GtkBox::new(Horizontal, 6);
    let label = Label::new(None);
    label.set_halign(Start);
    label.set_hexpand(true);
    label.set_xalign(0.0);
    row.append(&label);
    let mut buttons = Vec::new();
    for text in labels {
        let button = Button::with_label(text);
        row.append(&button);
        buttons.push(button);
    }
    (row, label, buttons)
}

fn refresh_planter_ui(account: u32, config: &ConfigRef, labels: &[Label], buttons: &[Button]) {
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

fn refresh_blender_ui(account: u32, labels: &[Label], buttons: &[Button]) {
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
        if let Some(label) = labels.get(index) {
            label.set_text(&text);
        }
        if let Some(button) = buttons.get(index) {
            button.set_label(if item.is_none() { "Add" } else { "Clear" });
        }
    }
}

fn refresh_shrine_ui(account: u32, labels: &[Label], buttons: &[Button]) {
    let state = BlenderShrineState::load(account);
    let now = now_unix();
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
        if let Some(label) = labels.get(index) {
            label.set_text(&text);
        }
        if let Some(button) = buttons.get(index) {
            button.set_label(if item.is_none() { "Add" } else { "Clear" });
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
        field_combo.append(
            Some(field.as_str()),
            &format!(
                "{} ({})",
                field.label(),
                short_nectar(crate::core::planters::Nectar::for_field(field))
            ),
        );
    }
    field_combo.set_active_id(Some(FieldKind::ALL[0].as_str()));
    content.append(&labeled_row("Field", &field_combo));

    let planter_combo = ComboBoxText::new();
    for kind in crate::core::planters::PlanterKind::ALL {
        planter_combo.append(Some(kind.as_str()), kind.label());
    }
    planter_combo.set_active_id(Some(crate::core::planters::PlanterKind::ALL[0].as_str()));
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
                .and_then(|id| crate::core::planters::PlanterKind::parse(&id));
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

fn short_nectar(nectar: crate::core::planters::Nectar) -> &'static str {
    use crate::core::planters::Nectar;
    match nectar {
        Nectar::Comforting => "COM",
        Nectar::Refreshing => "REF",
        Nectar::Satisfying => "SAT",
        Nectar::Motivating => "MOT",
        Nectar::Invigorating => "INV",
    }
}
