use std::{cell::Cell, rc::Rc};

use gtk::{
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, labeled_row, placeholder_page, section, spin_with_default};
use crate::core::blender_shrine::{BlenderItem, BlenderShrineState, RepeatLimit};
use crate::log_error;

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

    let sub_stack = gtk::Stack::builder().visible(true).vexpand(true).build();
    let switcher = gtk::StackSwitcher::builder().stack(&sub_stack).build();
    switcher.set_halign(Start);
    outer.prepend(&switcher);

    let collect_page = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let (collect_frame, collect_box) = section("Collect");
    for label in ["Clock (tickets)", "Mondo", "Ant", "Honeystorm"] {
        collect_box.append(&disabled_check(label));
    }
    collect_page.append(&collect_frame);

    let (memory_frame, memory_box) = section("Memory Match");
    let memory_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    for (index, label) in ["Normal", "Night", "Mega", "Extreme"]
        .into_iter()
        .enumerate()
    {
        memory_grid.attach(
            &disabled_check(label),
            (index % 2) as i32,
            (index / 2) as i32,
            1,
            1,
        );
    }
    memory_box.append(&memory_grid);
    let memory_options = Button::with_label("Options");
    memory_options.set_sensitive(false);
    memory_box.append(&memory_options);
    collect_page.append(&memory_frame);

    let (dispensers_frame, dispensers_box) = section("Dispensers");
    let dispensers_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    let coconut_check = CheckButton::with_label("Coconut");
    coconut_check.set_halign(Start);
    coconut_check.set_active(config.borrow().boost.coconut_dis_check);
    let coconut_syncing = Rc::new(Cell::new(false));
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&coconut_syncing);
        coconut_check.connect_toggled(move |check| {
            if syncing.get() {
                return;
            }
            {
                let mut current = config.borrow_mut();
                current.merge_disk_boost_runtime(account);
                current.boost.coconut_dis_check = check.is_active();
            }
            if let Err(error) = config.borrow().save_settings(account) {
                log_error!(account, "failed to save settings: {error:#}");
            }
        });
    }
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&coconut_syncing);
        let check = coconut_check.clone();
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            let value = config.borrow().boost.coconut_dis_check;
            if check.is_active() != value {
                syncing.set(true);
                check.set_active(value);
                syncing.set(false);
            }
            glib::ControlFlow::Continue
        });
    }
    for (index, label) in [
        "Honey",
        "Treat",
        "Blueberry",
        "Strawberry",
        "Coconut",
        "Royal Jelly",
        "Glue",
        "Robo Pass",
    ]
    .into_iter()
    .enumerate()
    {
        let widget: CheckButton = if label == "Coconut" {
            coconut_check.clone()
        } else {
            disabled_check(label)
        };
        dispensers_grid.attach(&widget, (index % 2) as i32, (index / 2) as i32, 1, 1);
    }
    dispensers_box.append(&dispensers_grid);
    collect_page.append(&dispensers_frame);

    let (beesmas_frame, beesmas_box) = section("Beesmas (Inactive)");
    let beesmas_grid = Grid::builder().column_spacing(16).row_spacing(4).build();
    for (index, label) in [
        "Allow Gather Interrupt",
        "Stockings",
        "Honey Wreath",
        "Feast",
        "Robo Party De-level",
        "Gingerbread",
        "Snow Machine",
        "Candles",
        "Winter Memory Match",
        "Samovar",
        "Lid Art",
        "Gummy Beacon",
    ]
    .into_iter()
    .enumerate()
    {
        beesmas_grid.attach(
            &disabled_check(label),
            (index % 3) as i32,
            (index / 3) as i32,
            1,
            1,
        );
    }
    beesmas_box.append(&beesmas_grid);
    collect_page.append(&beesmas_frame);

    collect_page.append(&build_blender_config(account, &outer));

    let kill_page = placeholder_page(
        "Kill",
        "Natro Macro's Kill sub-tab (Bug Run, Vicious Bee, Mondo, quests and boss settings) is outlined here for the future slice.",
    );

    sub_stack.add_titled(&collect_page, Some("collect"), "Collect");
    sub_stack.add_titled(&kill_page, Some("kill"), "Kill");

    outer
}

fn disabled_check(label: &str) -> CheckButton {
    let check = CheckButton::with_label(label);
    check.set_sensitive(false);
    check.set_halign(Start);
    check
}

fn build_blender_config(account: u32, root_box: &GtkBox) -> Frame {
    let (frame, content) = section("Blender");
    let columns = GtkBox::new(Horizontal, 16);
    let mut data_labels = Vec::new();
    let mut item_labels = Vec::new();
    let mut buttons = Vec::new();
    for _ in 0..3 {
        let column = GtkBox::new(Vertical, 4);
        let data = Label::new(None);
        data.set_halign(Start);
        let item = Label::new(None);
        item.set_halign(Start);
        let button = Button::with_label("Add");
        column.append(&data);
        column.append(&item);
        column.append(&button);
        columns.append(&column);
        data_labels.push(data);
        item_labels.push(item);
        buttons.push(button);
    }
    content.append(&columns);

    let refresh: Rc<dyn Fn()> = {
        let data_labels = data_labels.clone();
        let item_labels = item_labels.clone();
        let buttons = buttons.clone();
        Rc::new(move || {
            refresh_blender_panel(account, &data_labels, &item_labels, &buttons);
        })
    };
    refresh();
    {
        let refresh = Rc::clone(&refresh);
        glib::timeout_add_local(std::time::Duration::from_secs(1), move || {
            refresh();
            glib::ControlFlow::Continue
        });
    }

    for (slot, button) in buttons.iter().enumerate() {
        let refresh_button = Rc::clone(&refresh);
        let root = root_box.clone();
        button.connect_clicked(move |_| {
            let mut state = BlenderShrineState::load(account);
            if state.blender[slot].item.is_none() {
                let parent = root.root().and_downcast::<Window>();
                open_add_blender_dialog(
                    parent.as_ref(),
                    account,
                    slot,
                    Rc::clone(&refresh_button),
                    &BlenderItem::ALL,
                );
            } else {
                if state.blender_clear(slot)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Blender settings: {error:#}");
                }
                refresh_button();
            }
        });
    }
    frame
}

fn refresh_blender_panel(
    account: u32,
    data_labels: &[Label],
    item_labels: &[Label],
    buttons: &[Button],
) {
    let state = BlenderShrineState::load(account);
    for slot in 0..3 {
        let entry = &state.blender[slot];
        let data = match entry.item {
            Some(_) => format!(
                "({}) [{}]",
                entry.amount,
                match entry.index {
                    RepeatLimit::Infinite => "∞".to_owned(),
                    RepeatLimit::Count(value) => value.to_string(),
                }
            ),
            None => "(0) [1]".to_owned(),
        };
        if let Some(label) = data_labels.get(slot) {
            label.set_text(&data);
        }
        if let Some(label) = item_labels.get(slot) {
            label.set_text(entry.item.map(BlenderItem::label).unwrap_or("No Item"));
        }
        if let Some(button) = buttons.get(slot) {
            button.set_label(if entry.item.is_none() { "Add" } else { "Clear" });
        }
    }
}

pub(crate) fn open_add_blender_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: Rc<dyn Fn()>,
    items: &[BlenderItem],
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
    for &item in items {
        item_combo.append(Some(item.as_str()), item.label());
    }
    item_combo.set_active_id(items.first().map(|item| item.as_str()));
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
                log_error!(account, "failed to save Blender settings: {error:#}");
                error_label.set_text("Could not save settings");
                return;
            }
            refresh();
            window.close();
        });
    }
    window.set_child(Some(&content));
    window.present();
}
