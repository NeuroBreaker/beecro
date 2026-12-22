use std::{cell::Cell, rc::Rc};

use gtk4 as gtk;
use gtk4::{
    Adjustment, Align::Start, Box as GtkBox, Label, Orientation::Horizontal, SpinButton, prelude::*,
};

pub fn build_page(base_speed: Rc<Cell<f64>>) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .halign(Start)
        .valign(Start)
        .margin_top(24)
        .margin_start(24)
        .margin_end(24)
        .margin_bottom(24)
        .build();

    let row = GtkBox::new(Horizontal, 12);
    let label = Label::new(Some("Base BSS speed (studs/s)"));
    let adjustment = Adjustment::new(base_speed.get(), 1.0, 500.0, 0.1, 1.0, 0.0);
    let spin = SpinButton::new(Some(&adjustment), 0.1, 2);
    spin.set_value(base_speed.get());
    spin.set_width_request(100);
    let shared = Rc::clone(&base_speed);
    spin.connect_value_changed(move |spin| shared.set(spin.value()));

    row.append(&label);
    row.append(&spin);
    page.append(&row);
    page
}
