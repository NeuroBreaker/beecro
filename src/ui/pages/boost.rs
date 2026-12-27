use std::{cell::Cell, rc::Rc};

use gtk::{
    Adjustment,
    Align::Start,
    Box as GtkBox, Button, CheckButton, ComboBoxText, Frame, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, SpinButton, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, labeled_row, section, spin_with_default};
use crate::core::blender_shrine::{BlenderShrineState, RepeatLimit, ShrineItem, timer_duration};
use crate::core::boost::{
    HotbarCondition, StickerPrinterEgg, StickerStackItem, cycle_field_booster,
    field_booster_enabled,
};
use crate::core::route::FieldKind;
use crate::log_error;

fn save_config(config: &ConfigRef, account: u32) {
    let result = config.borrow().save_settings(account);
    if let Err(error) = result {
        log_error!(account, "failed to save boost settings: {error:#}");
    }
}

fn hms(seconds: u32) -> String {
    timer_duration(i64::from(seconds))
}

fn show_message(parent: Option<&Window>, title: &str, body: &str) {
    let window = Window::builder()
        .title(title)
        .modal(true)
        .default_width(420)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = Label::new(Some(body));
    label.set_wrap(true);
    label.set_halign(Start);
    content.append(&label);
    let ok = Button::with_label("OK");
    {
        let window = window.clone();
        ok.connect_clicked(move |_| window.close());
    }
    content.append(&ok);
    window.set_child(Some(&content));
    window.present();
}

fn confirm_dialog(
    parent: Option<&Window>,
    title: &str,
    body: &str,
    yes_label: &str,
    no_label: &str,
    on_yes: Rc<dyn Fn()>,
) {
    confirm_dialog_result(
        parent,
        title,
        body,
        yes_label,
        no_label,
        on_yes,
        Rc::new(|| {}),
    );
}

fn confirm_dialog_result(
    parent: Option<&Window>,
    title: &str,
    body: &str,
    yes_label: &str,
    no_label: &str,
    on_yes: Rc<dyn Fn()>,
    on_no: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title(title)
        .modal(true)
        .default_width(420)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();
    let label = Label::new(Some(body));
    label.set_wrap(true);
    label.set_halign(Start);
    content.append(&label);
    let buttons = GtkBox::new(Horizontal, 8);
    let yes = Button::with_label(yes_label);
    let no = Button::with_label(no_label);
    {
        let window = window.clone();
        yes.connect_clicked(move |_| {
            window.close();
            on_yes();
        });
    }
    {
        let window = window.clone();
        no.connect_clicked(move |_| {
            window.close();
            on_no();
        });
    }
    buttons.append(&yes);
    buttons.append(&no);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.present();
}

fn make_spin(value: f64, min: f64, max: f64, step: f64, digits: u32) -> SpinButton {
    let adjustment = Adjustment::new(value, min, max, step, step.max(1.0), 0.0);
    let spin = SpinButton::new(Some(&adjustment), step, digits);
    spin.set_value(value);
    spin.set_width_request(90);
    spin
}

fn refresh_option_id(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as u32)
    } else {
        format!("{value}")
    }
}

const AFB_REFRESH_OPTIONS: [f64; 15] = [
    8.0, 8.5, 9.0, 9.5, 10.0, 10.5, 11.0, 11.5, 12.0, 12.5, 13.0, 13.5, 14.0, 14.5, 15.0,
];

const AFB_HELP: &str = "\
PURPOSE:
This option will use the selected Dice, Glitter, and Field Boosters automatically to build and maintain a field boost for your current gathering field (as defined in the Main tab).

THIS DOES NOT:
* quickly build your boost multiplier up to x4. If this is what you want then it is best to manually do this before using this feature.
* use items from your inventory. You must include the Dice and Glitter on your hotbar and make sure the slots match the settings.

HOW IT WORKS:
This field boost will be Re-buffed at the interval defined in the settings.
It will use the items that are selected in the following priority:
1) Free Field Booster, 2) Dice, 3) Glitter.
The Dice and Glitter item uses will be alternated so it can stack field boosts.
If there are any deactivation limits set, this option will disable itself once both the Dice and Glitter or the Hours limits have been reached.

RECOMMENDATIONS:
It is highly recommended to disable all other macro options except your gathering field.
This will ensure you are actually benefiting from the use of your materials!

Please reference the various \"?\" buttons for additional information.";

const AFB_ACTIVATION_WARNING: &str = "\
You have selected to \"Activate Automatic Field Boost\".

If no DEACTIVATION LIMITS are set then this option will continue to use the selected items until they are completely gone.

Please make ABSOLUTELY SURE that the settings you have selected are correct!";

const STICKER_ITEM_HELP: &str = "\
Choose the item you prefer to use for activating the Sticker Stack!

'Tickets' is the default option: it will use the 25 Tickets option to activate the boost.

'Sticker' is an option if you want to stack your Stickers. It will always use your first Sticker if there is one, otherwise it will stop using the Sticker Stack.

'Sticker+Tickets' is an option that uses all of your Stickers first, then uses your Tickets once you have run out of Stickers.";

const STICKER_MODE_HELP: &str = "\
Choose how long you want to wait between each Sticker Stack boost!

'Detect' is the default option: it will detect the time each boost lasts and will go back to activate the Sticker Stack when it's over.

The other option is a custom timer, you can set it to any value between 15 minutes and 24 hours, the macro will activate Sticker Stack at this time interval.

NOTE: If you change from a custom timer to 'Detect', the macro will still use your custom timer for the time until your next visit to the Sticker Stack.";

const STICKER_SKINS_HELP: &str = "\
Choose which Stickers you want to stack on the Sticker Stack.

If 'Hive' is checked, the macro will donate Hive Skins to the Sticker Stack after all normal Stickers have been used up. Otherwise, these will not be used.

If 'Cub' is checked, the macro will donate Cub Skins to the Sticker Stack after all normal Stickers and Hive Skins (if enabled) have been used up. Otherwise, these will not be used.

If 'Voucher' is checked, the macro will donate Vouchers to the Sticker Stack after all normal Stickers, Hive Skins, and Cubs (if enabled) have been used up. Otherwise, these will not be used.";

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
    let syncing = Rc::new(Cell::new(false));

    // Field Boost
    let (boost_frame, boost_box) = section("Field Boost");
    let mut booster_labels = Vec::new();
    let mut booster_left = Vec::new();
    let mut booster_right = Vec::new();
    for index in 0..3 {
        let row = GtkBox::new(Horizontal, 4);
        row.append(&Label::new(Some(&format!("{}:", index + 1))));
        let left = Button::with_label("<");
        let value = Label::new(None);
        value.set_width_chars(8);
        let right = Button::with_label(">");
        row.append(&left);
        row.append(&value);
        row.append(&right);
        boost_box.append(&row);
        booster_labels.push(value);
        booster_left.push(left);
        booster_right.push(right);
    }
    let mins_row = GtkBox::new(Horizontal, 8);
    mins_row.append(&Label::new(Some("Separate By:")));
    let mins_spin = make_spin(0.0, 0.0, 12.0, 1.0, 0);
    let mins_label = Label::new(None);
    mins_row.append(&mins_spin);
    mins_row.append(&mins_label);
    boost_box.append(&mins_row);

    let chaser_row = GtkBox::new(Horizontal, 8);
    let chaser_check = CheckButton::with_label("Gather in\nBoosted Field");
    chaser_check.set_halign(Start);
    let select_fields = Button::with_label("Select Boosted Gather Fields");
    chaser_row.append(&chaser_check);
    chaser_row.append(&select_fields);
    boost_box.append(&chaser_row);

    let afb_button = Button::with_label("Auto Field Boost\n[OFF]");
    chaser_row.append(&afb_button);

    // Wind Shrine (existing port)
    inner.append(&boost_frame);

    // Placeholder position for Wind Shrine; appended here to match Natro's Boost tab.
    // We append after creating the remaining widgets so refresh closures can be shared.

    // Hotbar Slots
    let (hotbar_frame, hotbar_box) = section("Hotbar Slots");
    let mut hotbar_combos = Vec::new();
    let mut hotbar_times = Vec::new();
    let mut hotbar_time_labels = Vec::new();
    let mut hotbar_maxes = Vec::new();
    let mut hotbar_specials = Vec::new();
    let mut hotbar_rows = Vec::new();
    for index in 0..6 {
        let slot = index + 2;
        let row = GtkBox::new(Horizontal, 6);
        row.append(&Label::new(Some(&format!("{slot}:"))));
        let combo = ComboBoxText::new();
        for condition in HotbarCondition::ALL {
            combo.append(Some(condition.as_str()), condition.label());
        }
        if config.borrow().boost.hotbar_while[index] == HotbarCondition::Glitter {
            combo.append(Some("Glitter"), "Glitter");
        }
        combo.set_active_id(Some(config.borrow().boost.hotbar_while[index].as_str()));
        row.append(&combo);
        let special = Label::new(None);
        row.append(&special);
        let time_spin = make_spin(900.0, 1.0, 99_999.0, 1.0, 0);
        row.append(&time_spin);
        let time_label = Label::new(None);
        row.append(&time_label);
        let max_spin = make_spin(1.0, 1.0, 100.0, 1.0, 0);
        let max_label = Label::new(Some("Until:"));
        row.append(&max_label);
        row.append(&max_spin);
        let percent = Label::new(Some("%"));
        row.append(&percent);
        hotbar_box.append(&row);
        hotbar_combos.push(combo);
        hotbar_specials.push(special);
        hotbar_times.push(time_spin);
        hotbar_time_labels.push(time_label);
        hotbar_maxes.push(max_spin);
        hotbar_rows.push((row, max_label, percent));
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let combo_clone = hotbar_combos[index].clone();
        combo_clone.connect_changed(move |combo| {
            if syncing.get() {
                return;
            }
            let Some(id) = combo.active_id() else {
                return;
            };
            let Some(condition) = HotbarCondition::parse(&id) else {
                return;
            };
            {
                let mut current = config.borrow_mut();
                current.boost.hotbar_while[index] = condition;
                if condition == HotbarCondition::Snowflake && current.boost.hotbar_max[index] == 0 {
                    current.boost.hotbar_max[index] = 1;
                }
            }
            save_config(&config, account);
        });
    }

    let (stickers_frame, stickers_box) = section("Stickers");
    let stack_check = CheckButton::with_label("Sticker Stack");
    stack_check.set_halign(Start);
    stickers_box.append(&stack_check);

    let timer_row = GtkBox::new(Horizontal, 6);
    timer_row.append(&Label::new(Some("Timer:")));
    let timer_left = Button::with_label("<");
    let timer_mode = Button::with_label("Detect");
    let timer_right = Button::with_label(">");
    let timer_help = Button::with_label("?");
    timer_row.append(&timer_left);
    timer_row.append(&timer_mode);
    timer_row.append(&timer_right);
    timer_row.append(&timer_help);
    stickers_box.append(&timer_row);

    let item_row = GtkBox::new(Horizontal, 6);
    item_row.append(&Label::new(Some("Item:")));
    let item_left = Button::with_label("<");
    let item_label = Label::new(None);
    item_label.set_width_chars(14);
    let item_right = Button::with_label(">");
    let item_help = Button::with_label("?");
    item_row.append(&item_left);
    item_row.append(&item_label);
    item_row.append(&item_right);
    item_row.append(&item_help);
    stickers_box.append(&item_row);

    let skins_row = GtkBox::new(Horizontal, 6);
    skins_row.append(&Label::new(Some("Skins:")));
    let hive_check = CheckButton::with_label("Hive");
    let cub_check = CheckButton::with_label("Cub");
    let voucher_check = CheckButton::with_label("Voucher");
    let skins_help = Button::with_label("?");
    skins_row.append(&hive_check);
    skins_row.append(&cub_check);
    skins_row.append(&voucher_check);
    skins_row.append(&skins_help);
    stickers_box.append(&skins_row);

    let printer_row = GtkBox::new(Horizontal, 6);
    let printer_check = CheckButton::with_label("Sticker Printer");
    printer_check.set_halign(Start);
    printer_row.append(&printer_check);
    printer_row.append(&Label::new(Some("Egg:")));
    let egg_left = Button::with_label("<");
    let egg_label = Label::new(None);
    egg_label.set_width_chars(9);
    let egg_right = Button::with_label(">");
    printer_row.append(&egg_left);
    printer_row.append(&egg_label);
    printer_row.append(&egg_right);
    stickers_box.append(&printer_row);

    inner.append(&build_shrine_config(account, &outer));
    inner.append(&hotbar_frame);
    inner.append(&stickers_frame);

    // Shared page refresh.
    let refresh: Rc<dyn Fn()> = {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let booster_labels = booster_labels.clone();
        let booster_left = booster_left.clone();
        let booster_right = booster_right.clone();
        let mins_spin = mins_spin.clone();
        let mins_label = mins_label.clone();
        let chaser_check = chaser_check.clone();
        let afb_button = afb_button.clone();
        let hotbar_combos = hotbar_combos.clone();
        let hotbar_times = hotbar_times.clone();
        let hotbar_time_labels = hotbar_time_labels.clone();
        let hotbar_maxes = hotbar_maxes.clone();
        let hotbar_specials = hotbar_specials.clone();
        let hotbar_rows = hotbar_rows
            .iter()
            .map(|(row, label, percent)| (row.clone(), label.clone(), percent.clone()))
            .collect::<Vec<_>>();
        let stack_check = stack_check.clone();
        let timer_left = timer_left.clone();
        let timer_mode = timer_mode.clone();
        let timer_right = timer_right.clone();
        let timer_help = timer_help.clone();
        let item_left = item_left.clone();
        let item_label = item_label.clone();
        let item_right = item_right.clone();
        let item_help = item_help.clone();
        let hive_check = hive_check.clone();
        let cub_check = cub_check.clone();
        let voucher_check = voucher_check.clone();
        let skins_help = skins_help.clone();
        let printer_check = printer_check.clone();
        let egg_left = egg_left.clone();
        let egg_label = egg_label.clone();
        let egg_right = egg_right.clone();
        Rc::new(move || {
            syncing.set(true);
            let boost = config.borrow().boost.clone();
            let enabled = field_booster_enabled(&boost.field_booster);
            for index in 0..3 {
                booster_labels[index].set_text(boost.field_booster[index].label());
                booster_left[index].set_sensitive(enabled[index]);
                booster_right[index].set_sensitive(enabled[index]);
            }
            mins_spin.set_value((boost.field_booster_mins / 5).min(12) as f64);
            mins_label.set_text(&format!("{} Mins", boost.field_booster_mins));
            chaser_check.set_active(boost.boost_chaser_check);
            afb_button.set_label(&format!(
                "Auto Field Boost\n[{}]",
                if boost.auto_field_boost_active {
                    "ON"
                } else {
                    "OFF"
                }
            ));
            for index in 0..6 {
                let condition = boost.hotbar_while[index];
                hotbar_combos[index].set_active_id(Some(condition.as_str()));
                hotbar_times[index].set_value(boost.hotbar_time[index] as f64);
                hotbar_time_labels[index].set_text(&hms(boost.hotbar_time[index]));
                hotbar_maxes[index].set_value(boost.hotbar_max[index].max(1) as f64);
                let (show_time, show_max, special) = match condition {
                    HotbarCondition::Never => (false, false, ""),
                    HotbarCondition::Always
                    | HotbarCondition::AtHive
                    | HotbarCondition::Gathering
                    | HotbarCondition::Attacking
                    | HotbarCondition::GatherStart => (true, false, ""),
                    HotbarCondition::Microconverter => (false, false, "@ Full Pack"),
                    HotbarCondition::Whirligig => (false, false, "@ Hive Return"),
                    HotbarCondition::Enzymes => (false, false, "@ Converting Balloon"),
                    HotbarCondition::Glitter => (false, false, "@ Boosted"),
                    HotbarCondition::Snowflake => (true, true, ""),
                };
                hotbar_specials[index].set_text(special);
                hotbar_specials[index].set_visible(!special.is_empty());
                hotbar_times[index].set_visible(show_time);
                hotbar_time_labels[index].set_visible(show_time);
                hotbar_maxes[index].set_visible(show_max);
                hotbar_rows[index].1.set_visible(show_max);
                hotbar_rows[index].2.set_visible(show_max);
            }
            stack_check.set_active(boost.sticker_stack_check);
            timer_left.set_sensitive(boost.sticker_stack_check);
            timer_right.set_sensitive(boost.sticker_stack_check);
            timer_help.set_sensitive(boost.sticker_stack_check);
            timer_mode.set_sensitive(boost.sticker_stack_check);
            let mode_label = if boost.sticker_stack_mode == 0 {
                "Detect".to_owned()
            } else {
                hms(boost.sticker_stack_timer)
            };
            timer_mode.set_label(&mode_label);
            let stickers_on = boost.sticker_stack_check && boost.sticker_stack_item.uses_stickers();
            item_left.set_sensitive(boost.sticker_stack_check);
            item_right.set_sensitive(boost.sticker_stack_check);
            item_help.set_sensitive(boost.sticker_stack_check);
            item_label.set_text(boost.sticker_stack_item.label());
            hive_check.set_sensitive(stickers_on);
            cub_check.set_sensitive(stickers_on);
            voucher_check.set_sensitive(stickers_on);
            skins_help.set_sensitive(boost.sticker_stack_check);
            hive_check.set_active(boost.sticker_stack_hive);
            cub_check.set_active(boost.sticker_stack_cub);
            voucher_check.set_active(boost.sticker_stack_voucher);
            printer_check.set_active(boost.sticker_printer_check);
            egg_left.set_sensitive(boost.sticker_printer_check);
            egg_right.set_sensitive(boost.sticker_printer_check);
            egg_label.set_text(boost.sticker_printer_egg.as_str());
            syncing.set(false);
        })
    };
    refresh();

    // Wire Field Boost controls.
    for index in 0..3 {
        for (button, right) in [
            (booster_left[index].clone(), false),
            (booster_right[index].clone(), true),
        ] {
            let config = Rc::clone(&config);
            let refresh = Rc::clone(&refresh);
            button.connect_clicked(move |_| {
                {
                    let mut current = config.borrow_mut();
                    cycle_field_booster(&mut current.boost.field_booster, index, right);
                }
                save_config(&config, account);
                refresh();
            });
        }
    }
    {
        let config = Rc::clone(&config);
        let syncing = Rc::clone(&syncing);
        let refresh = Rc::clone(&refresh);
        mins_spin.connect_value_changed(move |spin| {
            if syncing.get() {
                return;
            }
            let mins = ((spin.value().round() as u32) * 5).min(60);
            config.borrow_mut().boost.field_booster_mins = mins;
            save_config(&config, account);
            refresh();
        });
    }
    {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        let syncing = Rc::clone(&syncing);
        chaser_check.connect_toggled(move |check| {
            if syncing.get() {
                return;
            }
            let enabled = check.is_active();
            {
                let mut current = config.borrow_mut();
                if current.boost.boost_chaser_check == enabled {
                    return;
                }
                current.boost.boost_chaser_check = enabled;
                if enabled {
                    current.boost.auto_field_boost_active = false;
                }
            }
            save_config(&config, account);
            refresh();
        });
    }
    {
        let config = Rc::clone(&config);
        let outer = outer.clone();
        let refresh = Rc::clone(&refresh);
        select_fields.connect_clicked(move |_| {
            let parent = outer.root().and_downcast::<Window>();
            open_boosted_fields_dialog(
                parent.as_ref(),
                account,
                Rc::clone(&config),
                Rc::clone(&refresh),
            );
        });
    }
    {
        let config = Rc::clone(&config);
        let outer = outer.clone();
        let refresh = Rc::clone(&refresh);
        afb_button.connect_clicked(move |_| {
            let parent = outer.root().and_downcast::<Window>();
            open_afb_dialog(
                parent.as_ref(),
                account,
                Rc::clone(&config),
                Rc::clone(&refresh),
            );
        });
    }

    // Wire hotbar spin buttons.
    for index in 0..6 {
        {
            let config = Rc::clone(&config);
            let refresh = Rc::clone(&refresh);
            let syncing = Rc::clone(&syncing);
            hotbar_times[index].connect_value_changed(move |spin| {
                if syncing.get() {
                    return;
                }
                let value = (spin.value().round() as u32).clamp(1, 99_999);
                config.borrow_mut().boost.hotbar_time[index] = value;
                save_config(&config, account);
                refresh();
            });
        }
        {
            let config = Rc::clone(&config);
            let syncing = Rc::clone(&syncing);
            hotbar_maxes[index].connect_value_changed(move |spin| {
                if syncing.get() {
                    return;
                }
                let value = (spin.value().round() as u32).clamp(1, 100);
                config.borrow_mut().boost.hotbar_max[index] = value;
                save_config(&config, account);
            });
        }
    }

    // Wire Sticker Stack controls.
    {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        let syncing = Rc::clone(&syncing);
        stack_check.connect_toggled(move |check| {
            if syncing.get() {
                return;
            }
            let enabled = check.is_active();
            if config.borrow().boost.sticker_stack_check == enabled {
                return;
            }
            config.borrow_mut().boost.sticker_stack_check = enabled;
            save_config(&config, account);
            refresh();
        });
    }
    for button in [timer_left, timer_right] {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            let mut current = config.borrow_mut();
            if !current.boost.sticker_stack_check {
                return;
            }
            current.boost.sticker_stack_mode = if current.boost.sticker_stack_mode == 1 {
                0
            } else {
                1
            };
            drop(current);
            save_config(&config, account);
            refresh();
        });
    }
    {
        let config = Rc::clone(&config);
        let outer = outer.clone();
        let refresh = Rc::clone(&refresh);
        timer_mode.connect_clicked(move |_| {
            let mode = config.borrow().boost.sticker_stack_mode;
            if mode != 1 || !config.borrow().boost.sticker_stack_check {
                return;
            }
            let parent = outer.root().and_downcast::<Window>();
            open_sticker_timer_dialog(
                parent.as_ref(),
                account,
                Rc::clone(&config),
                Rc::clone(&refresh),
            );
        });
    }
    {
        let outer = outer.clone();
        timer_help.connect_clicked(move |_| {
            let parent = outer.root().and_downcast::<Window>();
            show_message(parent.as_ref(), "Sticker Stack Timer", STICKER_MODE_HELP);
        });
    }
    for (button, right) in [(item_left, false), (item_right, true)] {
        let config = Rc::clone(&config);
        let outer = outer.clone();
        let refresh = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            if !config.borrow().boost.sticker_stack_check {
                return;
            }
            let current = config.borrow().boost.sticker_stack_item;
            if current == StickerStackItem::Tickets {
                let config = Rc::clone(&config);
                let refresh = Rc::clone(&refresh);
                let parent = outer.root().and_downcast::<Window>();
                confirm_dialog(
                    parent.as_ref(),
                    "Sticker Stack",
                    "Consider trading all of your valuable stickers to alternative account, to ensure that you do not lose any valuable stickers. Are you sure you want to use Stickers?",
                    "Yes",
                    "No",
                    Rc::new(move || {
                        let mut item = config.borrow().boost.sticker_stack_item;
                        if item == StickerStackItem::Tickets {
                            item = cycle_sticker_item(item, right);
                            config.borrow_mut().boost.sticker_stack_item = item;
                            save_config(&config, account);
                            refresh();
                        }
                    }),
                );
                return;
            }
            let item = cycle_sticker_item(current, right);
            config.borrow_mut().boost.sticker_stack_item = item;
            save_config(&config, account);
            refresh();
        });
    }
    {
        let outer = outer.clone();
        item_help.connect_clicked(move |_| {
            let parent = outer.root().and_downcast::<Window>();
            show_message(parent.as_ref(), "Sticker Stack Item", STICKER_ITEM_HELP);
        });
    }
    {
        let outer = outer.clone();
        skins_help.connect_clicked(move |_| {
            let parent = outer.root().and_downcast::<Window>();
            show_message(parent.as_ref(), "Sticker Stack Skins", STICKER_SKINS_HELP);
        });
    }
    for (check, field, label, plural) in [
        (hive_check, 0_u8, "Hive", false),
        (cub_check, 1_u8, "Cub", false),
        (voucher_check, 2_u8, "Voucher", true),
    ] {
        let suppress = Rc::new(Cell::new(false));
        let config = Rc::clone(&config);
        let outer = outer.clone();
        let refresh = Rc::clone(&refresh);
        let syncing = Rc::clone(&syncing);
        check.connect_toggled(move |check| {
            if suppress.get() || syncing.get() {
                return;
            }
            let desired = check.is_active();
            let current = match field {
                0 => config.borrow().boost.sticker_stack_hive,
                1 => config.borrow().boost.sticker_stack_cub,
                _ => config.borrow().boost.sticker_stack_voucher,
            };
            if desired == current {
                return;
            }
            if desired {
                suppress.set(true);
                check.set_active(false);
                suppress.set(false);
                let parent = outer.root().and_downcast::<Window>();
                let config = Rc::clone(&config);
                let refresh = Rc::clone(&refresh);
                let suppress = Rc::clone(&suppress);
                let check_clone = check.clone();
                let body = format!(
                    "You have enabled the use of {label}{} on the Sticker Stack!\nAre you sure you want to enable this?",
                    if plural { "s" } else { " Skins" }
                );
                confirm_dialog(
                    parent.as_ref(),
                    "WARNING!!",
                    &body,
                    "Yes",
                    "No",
                    Rc::new(move || {
                        suppress.set(true);
                        check_clone.set_active(true);
                        suppress.set(false);
                        {
                            let mut current = config.borrow_mut();
                            match field {
                                0 => current.boost.sticker_stack_hive = true,
                                1 => current.boost.sticker_stack_cub = true,
                                _ => current.boost.sticker_stack_voucher = true,
                            }
                        }
                        save_config(&config, account);
                        refresh();
                    }),
                );
            } else {
                {
                    let mut current = config.borrow_mut();
                    match field {
                        0 => current.boost.sticker_stack_hive = false,
                        1 => current.boost.sticker_stack_cub = false,
                        _ => current.boost.sticker_stack_voucher = false,
                    }
                }
                save_config(&config, account);
                refresh();
            }
        });
    }

    // Sticker Printer controls.
    {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        let syncing = Rc::clone(&syncing);
        printer_check.connect_toggled(move |check| {
            if syncing.get() {
                return;
            }
            let enabled = check.is_active();
            if config.borrow().boost.sticker_printer_check == enabled {
                return;
            }
            config.borrow_mut().boost.sticker_printer_check = enabled;
            save_config(&config, account);
            refresh();
        });
    }
    for (button, right) in [(egg_left, false), (egg_right, true)] {
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        button.connect_clicked(move |_| {
            if !config.borrow().boost.sticker_printer_check {
                return;
            }
            let current = config.borrow().boost.sticker_printer_egg;
            let index = StickerPrinterEgg::ALL
                .iter()
                .position(|egg| *egg == current)
                .unwrap_or(0);
            let length = StickerPrinterEgg::ALL.len();
            let next = if right {
                (index + 1) % length
            } else {
                (index + length - 1) % length
            };
            config.borrow_mut().boost.sticker_printer_egg = StickerPrinterEgg::ALL[next];
            save_config(&config, account);
            refresh();
        });
    }

    outer
}

fn cycle_sticker_item(current: StickerStackItem, right: bool) -> StickerStackItem {
    let val = StickerStackItem::ALL;
    let current_index = val.iter().position(|item| *item == current).unwrap_or(0);
    // Natro's 1-based index `i` in nm_StickerStackItem.
    let i = match current {
        StickerStackItem::Tickets => 1,
        _ => current_index + 1,
    };
    let next_one_based = if right {
        (i % val.len()) + 1
    } else {
        ((val.len() + i - 2) % val.len()) + 1
    };
    val[next_one_based - 1]
}

fn open_sticker_timer_dialog(
    parent: Option<&Window>,
    account: u32,
    config: ConfigRef,
    refresh: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title("Sticker Stack Timer")
        .modal(true)
        .default_width(300)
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
    content.append(&Label::new(Some(
        "Enter the number of seconds (900-86400) to wait between each use of the Sticker Stack:",
    )));
    let spin = make_spin(
        config.borrow().boost.sticker_stack_timer as f64,
        900.0,
        86_400.0,
        1.0,
        0,
    );
    content.append(&spin);
    let buttons = GtkBox::new(Horizontal, 8);
    let ok = Button::with_label("OK");
    let cancel = Button::with_label("Cancel");
    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }
    {
        let window = window.clone();
        let config = Rc::clone(&config);
        let refresh = Rc::clone(&refresh);
        ok.connect_clicked(move |_| {
            let value = (spin.value().round() as u32).clamp(900, 86_400);
            config.borrow_mut().boost.sticker_stack_timer = value;
            save_config(&config, account);
            refresh();
            window.close();
        });
    }
    buttons.append(&ok);
    buttons.append(&cancel);
    content.append(&buttons);
    window.set_child(Some(&content));
    window.present();
}

fn open_boosted_fields_dialog(
    parent: Option<&Window>,
    account: u32,
    config: ConfigRef,
    refresh: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title("Select boosted gather fields")
        .modal(true)
        .default_width(420)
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
    let intro = Label::new(Some(
        "This option allows you to select which fields to gather in, if boosted.\nIf the free field booster boosts a field that is not selected here,\nthe macro will ignore it and continue with other tasks.",
    ));
    intro.set_halign(Start);
    content.append(&intro);
    let columns = GtkBox::new(Horizontal, 16);
    let blue = GtkBox::new(Vertical, 4);
    blue.append(&Label::new(Some("Blue")));
    let mountain = GtkBox::new(Vertical, 4);
    mountain.append(&Label::new(Some("Mountain top")));
    let red = GtkBox::new(Vertical, 4);
    red.append(&Label::new(Some("Red")));
    let other = GtkBox::new(Vertical, 4);
    other.append(&Label::new(Some("Other")));

    let fields: [(FieldKind, &str, &GtkBox); 16] = [
        (FieldKind::BlueFlower, "Blue Flower", &blue),
        (FieldKind::Bamboo, "Bamboo", &blue),
        (FieldKind::PineTree, "Pine Tree", &blue),
        (FieldKind::Stump, "Stump", &blue),
        (FieldKind::Dandelion, "Dandelion", &mountain),
        (FieldKind::Sunflower, "Sunflower", &mountain),
        (FieldKind::Clover, "Clover", &mountain),
        (FieldKind::Spider, "Spider", &mountain),
        (FieldKind::Pineapple, "Pineapple", &mountain),
        (FieldKind::Cactus, "Cactus", &mountain),
        (FieldKind::Pumpkin, "Pumpkin", &mountain),
        (FieldKind::Mushroom, "Mushroom", &red),
        (FieldKind::Strawberry, "Strawberry", &red),
        (FieldKind::Rose, "Rose", &red),
        (FieldKind::Pepper, "Pepper", &red),
        (FieldKind::Coconut, "Coconut", &other),
    ];
    for (field, label, column) in fields {
        let check = CheckButton::with_label(label);
        check.set_halign(Start);
        let active = config.borrow().boost.booster_checks.check(field);
        check.set_active(active);
        {
            let config = Rc::clone(&config);
            let refresh = Rc::clone(&refresh);
            let window = window.clone();
            check.connect_toggled(move |check| {
                let enabled = check.is_active();
                {
                    let mut current = config.borrow_mut();
                    current.boost.booster_checks.set(field, enabled);
                }
                save_config(&config, account);
                if field == FieldKind::Coconut && enabled {
                    let both = {
                        let mut current = config.borrow_mut();
                        let both = current.boost.boost_chaser_check;
                        if both {
                            current.boost.coconut_dis_check = true;
                        }
                        both
                    };
                    if both {
                        save_config(&config, account);
                        refresh();
                        show_message(
                            Some(&window),
                            "Coconut Dispenser Enabled!",
                            "Coconut Dispenser collection has been automatically enabled in the Collect Tab. This will allow the macro to boost and gather in coconut field every four hours.",
                        );
                    }
                }
            });
        }
        column.append(&check);
    }
    columns.append(&blue);
    columns.append(&mountain);
    columns.append(&red);
    columns.append(&other);
    content.append(&columns);
    window.set_child(Some(&content));
    window.present();
}

fn open_afb_dialog(
    parent: Option<&Window>,
    account: u32,
    config: ConfigRef,
    refresh_page: Rc<dyn Fn()>,
) {
    let window = Window::builder()
        .title("Auto Field Boost Settings")
        .modal(true)
        .default_width(560)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(6)
        .margin_top(12)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .build();

    let active_row = GtkBox::new(Horizontal, 8);
    let active_check =
        CheckButton::with_label("Activate Automatic Field Boost for Gathering Field:");
    active_check.set_active(config.borrow().boost.auto_field_boost_active);
    let field_label = Label::new(Some(config.borrow().field.label()));
    field_label.add_css_class("heading");
    active_row.append(&active_check);
    active_row.append(&field_label);
    content.append(&active_row);

    let help_row = GtkBox::new(Horizontal, 8);
    let what = Button::with_label("What does this do?");
    {
        let window = window.clone();
        what.connect_clicked(move |_| {
            show_message(Some(&window), "Auto Field Boost Description", AFB_HELP);
        });
    }
    help_row.append(&what);
    content.append(&help_row);

    let refresh_row = GtkBox::new(Horizontal, 6);
    let refresh_combo = ComboBoxText::new();
    for value in AFB_REFRESH_OPTIONS {
        let id = refresh_option_id(value);
        refresh_combo.append(Some(&id), &id);
    }
    let current_refresh = config.borrow().boost.auto_field_boost_refresh;
    let closest = AFB_REFRESH_OPTIONS
        .iter()
        .copied()
        .min_by(|a, b| {
            (a - current_refresh)
                .abs()
                .partial_cmp(&(b - current_refresh).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(12.5);
    refresh_combo.set_active_id(Some(&refresh_option_id(closest)));
    refresh_row.append(&Label::new(Some("Re-Buff Field Boost Every:")));
    refresh_row.append(&refresh_combo);
    refresh_row.append(&Label::new(Some("Minutes")));
    let refresh_help = Button::with_label("?");
    {
        let window = window.clone();
        refresh_help.connect_clicked(move |_| {
            show_message(
                Some(&window),
                "Re-Buff Field Boost",
                "This setting defines the time interval between each Field Boost buff.",
            );
        });
    }
    refresh_row.append(&refresh_help);
    content.append(&refresh_row);
    {
        let config = Rc::clone(&config);
        refresh_combo.connect_changed(move |combo| {
            let Some(id) = combo.active_id() else {
                return;
            };
            if let Ok(value) = id.parse::<f64>() {
                config.borrow_mut().boost.auto_field_boost_refresh = value.clamp(8.0, 15.0);
                save_config(&config, account);
            }
        });
    }

    content.append(&Label::new(Some("Use")));

    let dice_enable = CheckButton::with_label("Dice:");
    let glitter_enable = CheckButton::with_label("Glitter:");
    let field_enable = CheckButton::with_label("Free Field Boosters");
    let dice_hotbar = ComboBoxText::new();
    let glitter_hotbar = ComboBoxText::new();
    for combo in [&dice_hotbar, &glitter_hotbar] {
        combo.append(Some("None"), "None");
        for slot in 2..=7 {
            combo.append(Some(&slot.to_string()), &slot.to_string());
        }
    }
    let config_hotbar_id = |slot: Option<u8>| -> String {
        slot.map(|slot| slot.to_string())
            .unwrap_or_else(|| "None".to_owned())
    };
    dice_hotbar.set_active_id(Some(&config_hotbar_id(
        config.borrow().boost.afb_dice_hotbar,
    )));
    glitter_hotbar.set_active_id(Some(&config_hotbar_id(
        config.borrow().boost.afb_glitter_hotbar,
    )));
    dice_enable.set_active(config.borrow().boost.afb_dice_enable);
    glitter_enable.set_active(config.borrow().boost.afb_glitter_enable);
    field_enable.set_active(config.borrow().boost.afb_field_enable);

    let dice_limit_enable = ComboBoxText::new();
    let glitter_limit_enable = ComboBoxText::new();
    let hours_limit_enable = ComboBoxText::new();
    for combo in [
        &dice_limit_enable,
        &glitter_limit_enable,
        &hours_limit_enable,
    ] {
        combo.append(Some("Limit"), "Limit");
        combo.append(Some("None"), "None");
    }
    let limit_id = |enabled: bool| if enabled { "Limit" } else { "None" };
    dice_limit_enable.set_active_id(Some(limit_id(config.borrow().boost.afb_dice_limit_enable)));
    glitter_limit_enable.set_active_id(Some(limit_id(
        config.borrow().boost.afb_glitter_limit_enable,
    )));
    hours_limit_enable.set_active_id(Some(limit_id(config.borrow().boost.afb_hours_limit_enable)));

    let dice_limit_spin = make_spin(
        config.borrow().boost.afb_dice_limit as f64,
        0.0,
        999_999.0,
        1.0,
        0,
    );
    let glitter_limit_spin = make_spin(
        config.borrow().boost.afb_glitter_limit as f64,
        0.0,
        999_999.0,
        1.0,
        0,
    );
    let hours_limit_spin = make_spin(
        config.borrow().boost.afb_hours_limit,
        0.0,
        999_999.0,
        0.01,
        2,
    );

    let make_help = |title: &'static str, body: &'static str| -> Button {
        let button = Button::with_label("?");
        let window = window.clone();
        button.connect_clicked(move |_| {
            show_message(Some(&window), title, body);
        });
        button
    };
    let dice_help = make_help(
        "Enable Dice Use",
        "This setting indicates if you would like to use Field Dice (NOT Smooth or Loaded) to boost your current gathering field.\nThe Hotbar Slot indicates which slot on your hotbar contains these dice.\n\nThese Dice will be re-rolled until your your gathering field is boosted.\nIf Glitter is also selected the macro will alternate between using Dice and Glitter so it will stack Field Boost multipliers.\n\nCAUTION!!\nThis can use up a lot of dice quickly!\nIf you would like to limit the number of dice used for this, then make sure to set a limit for them in the DEACTIVATION LIMITS.",
    );
    let glitter_help = make_help(
        "Enable Glitter Use",
        "This setting indicates if you would like to use Glitter to boost your current gathering field.\nThe Hotbar Slot indicates which slot on your hotbar contains these dice.\n\nThe macro will only attempt to use Glitter if you are currently in the field.\nIf Dice is also selected the macro will alternate between using Dice and Glitter so it will stack Field Boost multipliers.",
    );
    let field_help = make_help(
        "Enable Free Field Booster Use",
        "This setting indicates if you would like to use the Free Field Boosters (Blue, Red, or Mountain Top) to boost your current gathering field.\n\nThe macro will determine which Field Booster applies for your current gathering field and will use the Free Field Booster first if it available.\nIf this does not boost your gathering field, the macro will use Dice or Glitter instead (if enabled in settings).",
    );
    let deactivation_help = make_help(
        "Deactivation Limits",
        "These settings are limits that you can set to deactivate (turn off) Auto Field Boost.\n\nIf any of the limits defined are met, then Auto Field Boost will be deactivated.",
    );
    let dice_limit_help = make_help(
        "Dice Limit Deactivation",
        "The setting of \"Limit\" will cause Auto Field Boost to become deactivated (turned off) after the specified total number of dice are used.\n\nThe setting of \"None\" indicates that there is no Dice use limit.\nThe macro will continue to use Dice for as long as Auto Field Boost is enabled.\n\nNOTE:\nThe counter for the used Dice is reset each time you activate Auto Field Boost, enable Dice, or press the Reset Used: 'Dice' button.",
    );
    let glitter_limit_help = make_help(
        "Glitter Limit Deactivation",
        "The setting of \"Limit\" will cause Auto Field Boost to become deactivated (turned off) after the specified total number of Glitter are used.\n\nThe setting of \"None\" indicates that there is no Glitter use limit.\nThe macro will continue to use Glitter for as long as Auto Field Boost is enabled.\n\nNOTE:\nThe counter for the used Glitter is reset each time you activate Auto Field Boost, enable Glitter, or press the Reset Used: 'Glitter' button.",
    );
    let hours_limit_help = make_help(
        "Hours Limit Deactivation",
        "The setting of \"Limit\" will cause Auto Field Boost to become deactivated (turned off) after the specified total number of Hours have elapsed since starting the macro.\n\nThe setting of \"None\" indicates that there is no Hours limit.\nThe macro will continue use Dice and/or Glitter (if enabled in settings) for as long as Auto Field Boost is enabled.\n\nNOTE:\nThe counter for the elapsed Hours is reset each time you stop the macro (F3).",
    );

    let use_grid = Grid::builder().column_spacing(8).row_spacing(4).build();
    use_grid.attach(&dice_help, 0, 0, 1, 1);
    use_grid.attach(&dice_enable, 1, 0, 1, 1);
    use_grid.attach(&dice_hotbar, 2, 0, 1, 1);
    use_grid.attach(&glitter_help, 0, 1, 1, 1);
    use_grid.attach(&glitter_enable, 1, 1, 1, 1);
    use_grid.attach(&glitter_hotbar, 2, 1, 1, 1);
    use_grid.attach(&field_help, 0, 2, 1, 1);
    use_grid.attach(&field_enable, 1, 2, 1, 1);
    content.append(&use_grid);

    content.append(&Label::new(Some("Hotbar Slot")));
    let limits_header = GtkBox::new(Horizontal, 8);
    limits_header.append(&Label::new(Some("DEACTIVATION LIMITS:")));
    content.append(&limits_header);

    let reset_row = GtkBox::new(Horizontal, 8);
    reset_row.append(&Label::new(Some("Reset Used:")));
    let reset_dice = Button::with_label("Dice");
    let reset_glitter = Button::with_label("Glitter");
    reset_row.append(&reset_dice);
    reset_row.append(&reset_glitter);
    content.append(&reset_row);

    let limits_grid = Grid::builder().column_spacing(6).row_spacing(4).build();
    limits_grid.attach(&deactivation_help, 1, 0, 1, 1);
    limits_grid.attach(&dice_limit_help, 0, 0, 1, 1);
    limits_grid.attach(&dice_limit_enable, 2, 0, 1, 1);
    limits_grid.attach(&Label::new(Some("to")), 3, 0, 1, 1);
    limits_grid.attach(&dice_limit_spin, 4, 0, 1, 1);
    limits_grid.attach(&Label::new(Some("Dice Used")), 5, 0, 1, 1);
    limits_grid.attach(&glitter_limit_help, 0, 1, 1, 1);
    limits_grid.attach(&glitter_limit_enable, 2, 1, 1, 1);
    limits_grid.attach(&Label::new(Some("to")), 3, 1, 1, 1);
    limits_grid.attach(&glitter_limit_spin, 4, 1, 1, 1);
    limits_grid.attach(&Label::new(Some("Glitter Used")), 5, 1, 1, 1);
    limits_grid.attach(&hours_limit_help, 0, 2, 1, 1);
    limits_grid.attach(
        &Label::new(Some("Deactivate Field Boosting After:")),
        1,
        2,
        2,
        1,
    );
    limits_grid.attach(&hours_limit_enable, 2, 2, 1, 1);
    limits_grid.attach(&Label::new(Some("to")), 3, 2, 1, 1);
    limits_grid.attach(&hours_limit_spin, 4, 2, 1, 1);
    limits_grid.attach(&Label::new(Some("Hours")), 5, 2, 1, 1);
    content.append(&limits_grid);

    let refresh_limits = {
        let dice_enable = dice_enable.clone();
        let glitter_enable = glitter_enable.clone();
        let dice_hotbar = dice_hotbar.clone();
        let glitter_hotbar = glitter_hotbar.clone();
        let dice_limit_enable = dice_limit_enable.clone();
        let glitter_limit_enable = glitter_limit_enable.clone();
        let hours_limit_enable = hours_limit_enable.clone();
        let dice_limit_spin = dice_limit_spin.clone();
        let glitter_limit_spin = glitter_limit_spin.clone();
        let hours_limit_spin = hours_limit_spin.clone();
        Rc::new(move || {
            let dice = dice_enable.is_active();
            let glitter = glitter_enable.is_active();
            dice_hotbar.set_sensitive(dice);
            glitter_hotbar.set_sensitive(glitter);
            dice_limit_enable.set_sensitive(dice);
            glitter_limit_enable.set_sensitive(glitter);
            dice_limit_spin
                .set_sensitive(dice && dice_limit_enable.active_id().as_deref() == Some("Limit"));
            glitter_limit_spin.set_sensitive(
                glitter && glitter_limit_enable.active_id().as_deref() == Some("Limit"),
            );
            hours_limit_spin
                .set_sensitive(hours_limit_enable.active_id().as_deref() == Some("Limit"));
        })
    };
    refresh_limits();

    {
        let window = window.clone();
        let config = Rc::clone(&config);
        let refresh_page = Rc::clone(&refresh_page);
        let active_check_handle = active_check.clone();
        let suppress = Rc::new(Cell::new(false));
        active_check.connect_toggled(move |check| {
            if suppress.get() {
                return;
            }
            if check.is_active() {
                if !config.borrow().boost.auto_field_boost_active {
                    let parent = Some(&window);
                    let config_yes = Rc::clone(&config);
                    let refresh_yes = Rc::clone(&refresh_page);
                    let suppress_no = Rc::clone(&suppress);
                    let active_check_no = active_check_handle.clone();
                    let config_no = Rc::clone(&config);
                    let refresh_no = Rc::clone(&refresh_page);
                    confirm_dialog_result(
                        parent,
                        "WARNING!!",
                        AFB_ACTIVATION_WARNING,
                        "Ok",
                        "Cancel",
                        Rc::new(move || {
                            {
                                let mut current = config_yes.borrow_mut();
                                current.boost.auto_field_boost_active = true;
                                current.boost.afb_dice_used = 0;
                                current.boost.afb_glitter_used = 0;
                                current.boost.boost_chaser_check = false;
                            }
                            save_config(&config_yes, account);
                            refresh_yes();
                        }),
                        Rc::new(move || {
                            suppress_no.set(true);
                            active_check_no.set_active(false);
                            suppress_no.set(false);
                            let was_active = config_no.borrow().boost.auto_field_boost_active;
                            if was_active {
                                config_no.borrow_mut().boost.auto_field_boost_active = false;
                                save_config(&config_no, account);
                                refresh_no();
                            }
                        }),
                    );
                }
            } else if config.borrow().boost.auto_field_boost_active {
                {
                    let mut current = config.borrow_mut();
                    current.boost.auto_field_boost_active = false;
                }
                save_config(&config, account);
                refresh_page();
            }
        });
    }
    {
        let config = Rc::clone(&config);
        let refresh_limits = Rc::clone(&refresh_limits);
        let refresh_page = Rc::clone(&refresh_page);
        dice_enable.connect_toggled(move |check| {
            let enabled = check.is_active();
            {
                let mut current = config.borrow_mut();
                if current.boost.afb_dice_enable == enabled {
                    return;
                }
                current.boost.afb_dice_enable = enabled;
                if enabled {
                    current.boost.afb_dice_used = 0;
                }
            }
            save_config(&config, account);
            refresh_limits();
            refresh_page();
        });
    }
    {
        let config = Rc::clone(&config);
        let refresh_limits = Rc::clone(&refresh_limits);
        let refresh_page = Rc::clone(&refresh_page);
        glitter_enable.connect_toggled(move |check| {
            let enabled = check.is_active();
            {
                let mut current = config.borrow_mut();
                if current.boost.afb_glitter_enable == enabled {
                    return;
                }
                current.boost.afb_glitter_enable = enabled;
                if enabled {
                    current.boost.afb_glitter_used = 0;
                }
            }
            save_config(&config, account);
            refresh_limits();
            refresh_page();
        });
    }
    {
        let config = Rc::clone(&config);
        let refresh_page = Rc::clone(&refresh_page);
        field_enable.connect_toggled(move |check| {
            let enabled = check.is_active();
            if config.borrow().boost.afb_field_enable == enabled {
                return;
            }
            config.borrow_mut().boost.afb_field_enable = enabled;
            save_config(&config, account);
            refresh_page();
        });
    }
    for (combo, dice) in [(dice_hotbar, true), (glitter_hotbar, false)] {
        let config = Rc::clone(&config);
        combo.connect_changed(move |combo| {
            let Some(id) = combo.active_id() else {
                return;
            };
            let slot = if id == "None" {
                None
            } else {
                id.parse::<u8>().ok().filter(|slot| (2..=7).contains(slot))
            };
            if dice {
                config.borrow_mut().boost.afb_dice_hotbar = slot;
            } else {
                config.borrow_mut().boost.afb_glitter_hotbar = slot;
            }
            save_config(&config, account);
        });
    }
    for (combo, kind) in [
        (dice_limit_enable, 0_u8),
        (glitter_limit_enable, 1_u8),
        (hours_limit_enable, 2_u8),
    ] {
        let config = Rc::clone(&config);
        let refresh_limits = Rc::clone(&refresh_limits);
        combo.connect_changed(move |combo| {
            let enabled = combo.active_id().as_deref() == Some("Limit");
            {
                let mut current = config.borrow_mut();
                match kind {
                    0 => current.boost.afb_dice_limit_enable = enabled,
                    1 => current.boost.afb_glitter_limit_enable = enabled,
                    _ => current.boost.afb_hours_limit_enable = enabled,
                }
            }
            save_config(&config, account);
            refresh_limits();
        });
    }
    {
        let config = Rc::clone(&config);
        dice_limit_spin.connect_value_changed(move |spin| {
            config.borrow_mut().boost.afb_dice_limit = (spin.value().round() as u32).min(999_999);
            save_config(&config, account);
        });
    }
    {
        let config = Rc::clone(&config);
        glitter_limit_spin.connect_value_changed(move |spin| {
            config.borrow_mut().boost.afb_glitter_limit =
                (spin.value().round() as u32).min(999_999);
            save_config(&config, account);
        });
    }
    {
        let config = Rc::clone(&config);
        hours_limit_spin.connect_value_changed(move |spin| {
            config.borrow_mut().boost.afb_hours_limit = spin.value().max(0.0);
            save_config(&config, account);
        });
    }
    {
        let config = Rc::clone(&config);
        reset_dice.connect_clicked(move |_| {
            config.borrow_mut().boost.afb_dice_used = 0;
            save_config(&config, account);
        });
    }
    {
        let config = Rc::clone(&config);
        reset_glitter.connect_clicked(move |_| {
            config.borrow_mut().boost.afb_glitter_used = 0;
            save_config(&config, account);
        });
    }

    window.set_child(Some(&content));
    window.present();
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
