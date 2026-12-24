use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk4 as gtk;
use gtk4::{
    Adjustment, Align::Start, Box as GtkBox, Label, Orientation::Horizontal, SpinButton, prelude::*,
};

use crate::core::config::GatherConfig;
use crate::log_error;

pub fn build_page(
    base_speed: Rc<Cell<f64>>,
    sensitivity: Rc<Cell<f64>>,
    config: Rc<RefCell<GatherConfig>>,
    account: u32,
) -> GtkBox {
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

    fn set_base_speed(config: &mut GatherConfig, value: f64) {
        config.base_speed = value;
    }
    fn set_sensitivity(config: &mut GatherConfig, value: f64) {
        config.sensitivity = value;
    }

    for (label_text, value, min, max, step, digits, shared, apply) in [
        (
            "Base BSS speed (studs/s)",
            base_speed.get(),
            1.0,
            500.0,
            0.1,
            2,
            base_speed,
            set_base_speed as fn(&mut GatherConfig, f64),
        ),
        (
            "Roblox sensitivity (1 = default)",
            sensitivity.get(),
            0.01,
            10.0,
            0.01,
            2,
            sensitivity,
            set_sensitivity as fn(&mut GatherConfig, f64),
        ),
    ] {
        let row = GtkBox::new(Horizontal, 12);
        let label = Label::new(Some(label_text));
        let adjustment = Adjustment::new(value, min, max, step, 1.0, 0.0);
        let spin = SpinButton::new(Some(&adjustment), step, digits);
        spin.set_value(value);
        spin.set_width_request(100);
        let config = Rc::clone(&config);
        spin.connect_value_changed(move |spin| {
            shared.set(spin.value());
            let mut current = config.borrow_mut();
            apply(&mut current, spin.value());
            if let Err(error) = current.save_settings(account) {
                log_error!(account, "failed to save settings: {error:#}");
            }
        });
        row.append(&label);
        row.append(&spin);
        page.append(&row);
    }
    page
}
