use std::rc::Rc;

use gtk::{
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, labeled_row, section, spin_with_default};
use crate::core::blender_shrine::{BlenderShrineState, RepeatLimit, ShrineItem};
use crate::log_error;

pub fn build_page(account: u32, _config: ConfigRef) -> GtkBox {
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

    let (boost_frame, boost_box) = section("Field Boost");
    for label in ["Gather in Boosted Field", "Select Boosted Gather Fields"] {
        boost_box.append(&disabled_check(label));
    }
    let booster_row = GtkBox::new(Horizontal, 12);
    for slot in 1..=3 {
        booster_row.append(&Label::new(Some(&format!("{slot}: None"))));
    }
    boost_box.append(&booster_row);
    inner.append(&boost_frame);

    let (hotbar_frame, hotbar_box) = section("Hotbar Slots");
    hotbar_box.append(&Label::new(Some(
        "Hotbar boost slot settings are not ported yet.",
    )));
    inner.append(&hotbar_frame);

    inner.append(&build_shrine_config(account, &outer));

    let (stickers_frame, stickers_box) = section("Stickers");
    for label in ["Sticker Stack", "Sticker Printer"] {
        stickers_box.append(&disabled_check(label));
    }
    inner.append(&stickers_frame);

    outer
}

fn disabled_check(label: &str) -> CheckButton {
    let check = CheckButton::with_label(label);
    check.set_sensitive(false);
    check.set_halign(Start);
    check
}

fn build_shrine_config(account: u32, root_box: &GtkBox) -> Frame {
    let (frame, content) = section("Wind Shrine");
    let columns = GtkBox::new(Horizontal, 16);
    let mut data_labels = Vec::new();
    let mut item_labels = Vec::new();
    let mut buttons = Vec::new();
    for _ in 0..2 {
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
            refresh_shrine_panel(account, &data_labels, &item_labels, &buttons);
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
            if state.shrine[slot].item.is_none() {
                let parent = root.root().and_downcast::<Window>();
                let items = main_gui_shrine_items();
                open_add_shrine_dialog(
                    parent.as_ref(),
                    account,
                    slot,
                    Rc::clone(&refresh_button),
                    &items,
                );
            } else {
                if state.shrine_clear(slot)
                    && let Err(error) = state.save(account)
                {
                    log_error!(account, "failed to save Wind Shrine settings: {error:#}");
                }
                refresh_button();
            }
        });
    }
    frame
}

fn refresh_shrine_panel(
    account: u32,
    data_labels: &[Label],
    item_labels: &[Label],
    buttons: &[Button],
) {
    let state = BlenderShrineState::load(account);
    for slot in 0..2 {
        let entry = &state.shrine[slot];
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
            label.set_text(entry.item.map(ShrineItem::label).unwrap_or("No Item"));
        }
        if let Some(button) = buttons.get(slot) {
            button.set_label(if entry.item.is_none() { "Add" } else { "Clear" });
        }
    }
}

fn main_gui_shrine_items() -> Vec<ShrineItem> {
    let mut items = ShrineItem::ALL.to_vec();
    if let (Some(ant), Some(cloud)) = (
        items.iter().position(|item| *item == ShrineItem::AntPass),
        items.iter().position(|item| *item == ShrineItem::CloudVial),
    ) {
        items.swap(ant, cloud);
    }
    items
}

pub(crate) fn open_add_shrine_dialog(
    parent: Option<&Window>,
    account: u32,
    slot_index: usize,
    refresh: Rc<dyn Fn()>,
    items: &[ShrineItem],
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
                log_error!(account, "failed to save Wind Shrine settings: {error:#}");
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
