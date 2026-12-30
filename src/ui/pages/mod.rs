pub mod boost;
pub mod collect;
pub mod gather;
pub mod planters;
pub mod settings;
pub mod status;
pub mod timers;

use std::{
    cell::RefCell,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use gtk::{
    Adjustment,
    Align::Start,
    Box as GtkBox, Frame, Label,
    Orientation::{Horizontal, Vertical},
    SpinButton,
    prelude::*,
};
use gtk4 as gtk;

use crate::core::config::GatherConfig;

pub(crate) type ConfigRef = Rc<RefCell<GatherConfig>>;

pub(crate) fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

pub(crate) fn labeled_row(label: &str, widget: &impl IsA<gtk::Widget>) -> GtkBox {
    let row = GtkBox::new(Horizontal, 8);
    let label = Label::new(Some(label));
    label.set_halign(Start);
    label.set_width_chars(18);
    row.append(&label);
    row.append(widget);
    row
}

pub(crate) fn section(title: &str) -> (Frame, GtkBox) {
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

pub(crate) fn spin_with_default(value: f64, min: f64, max: f64) -> SpinButton {
    let adjustment = Adjustment::new(value, min, max, 1.0, 5.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.0, 0);
    spin.set_value(value);
    spin.set_width_request(60);
    spin
}

pub fn placeholder_page(title: &str, body: &str) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Vertical)
        .spacing(12)
        .halign(Start)
        .valign(Start)
        .margin_top(24)
        .margin_start(24)
        .margin_end(24)
        .margin_bottom(24)
        .build();
    let heading = Label::new(Some(title));
    heading.set_halign(Start);
    heading.add_css_class("title-4");
    let note = Label::new(Some(body));
    note.set_halign(Start);
    note.set_wrap(true);
    note.set_max_width_chars(80);
    page.append(&heading);
    page.append(&note);
    page
}
