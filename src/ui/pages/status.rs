use std::{cell::Cell, rc::Rc};

use gtk::{
    Align::Start,
    Box as GtkBox, Button, CheckButton, Entry, Grid, Label,
    Orientation::{Horizontal, Vertical},
    ScrolledWindow, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use super::{ConfigRef, now_unix, section};
use crate::core::config::GatherConfig;
use crate::core::launch::saved_display;
use crate::core::status::{self as core_status, DiscordMode, StatusConfig};
use crate::log_error;

fn mutate_status(config: &ConfigRef, account: u32, change: impl FnOnce(&mut StatusConfig)) {
    let mut current = config.borrow_mut();
    current.merge_disk_status_runtime(account);
    change(&mut current.status);
    if let Err(error) = current.save_status_settings(account) {
        log_error!(account, "failed to save status settings: {error:#}");
    }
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

fn status_check<F>(
    label: &str,
    value: bool,
    config: &ConfigRef,
    account: u32,
    set: F,
) -> CheckButton
where
    F: Fn(&mut StatusConfig, bool) + 'static,
{
    let check = CheckButton::with_label(label);
    check.set_active(value);
    check.set_halign(Start);
    let config = Rc::clone(config);
    check.connect_toggled(move |check| {
        mutate_status(&config, account, |status| set(status, check.is_active()));
    });
    check
}

fn status_entry<F>(value: &str, config: &ConfigRef, account: u32, set: F) -> Entry
where
    F: Fn(&mut StatusConfig, String) + 'static,
{
    let entry = Entry::new();
    entry.set_text(value);
    entry.set_hexpand(true);
    let config = Rc::clone(config);
    entry.connect_changed(move |entry| {
        let text = entry.text().to_string();
        mutate_status(&config, account, |status| set(status, text));
    });
    entry
}

fn status_entry_validated<F>(
    value: &str,
    config: &ConfigRef,
    account: u32,
    validate: fn(&str) -> Option<String>,
    set: F,
) -> Entry
where
    F: Fn(&mut StatusConfig, String) + 'static,
{
    let entry = Entry::new();
    entry.set_text(value);
    entry.set_hexpand(true);
    let config = Rc::clone(config);
    entry.connect_changed(move |entry| {
        let text = entry.text().to_string();
        if text.trim().is_empty() {
            mutate_status(&config, account, |status| set(status, String::new()));
        } else if let Some(valid) = validate(&text) {
            mutate_status(&config, account, |status| set(status, valid));
        }
    });
    entry
}

fn paste_button(
    parent: Option<Window>,
    entry: &Entry,
    validate: fn(&str) -> Option<String>,
    invalid_title: &'static str,
    invalid_body: &'static str,
) -> Button {
    let button = Button::with_label("Paste");
    let entry = entry.clone();
    button.connect_clicked(move |_| {
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        let entry = entry.clone();
        let parent = parent.clone();
        display
            .clipboard()
            .read_text_async(None::<&gtk::gio::Cancellable>, move |result| {
                let Ok(Some(text)) = result else {
                    return;
                };
                match validate(&text) {
                    Some(valid) => entry.set_text(&valid),
                    None => show_message(parent.as_ref(), invalid_title, invalid_body),
                }
            });
    });
    button
}

fn copy_button(entry: &Entry) -> Button {
    let button = Button::with_label("Copy");
    let entry = entry.clone();
    button.connect_clicked(move |_| {
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&entry.text());
        }
    });
    button
}

fn entry_with_buttons(
    parent: Option<&Window>,
    entry: &Entry,
    validate: fn(&str) -> Option<String>,
    invalid_title: &'static str,
    invalid_body: &'static str,
    copy: bool,
) -> GtkBox {
    let paste = paste_button(
        parent.cloned(),
        entry,
        validate,
        invalid_title,
        invalid_body,
    );
    let row = GtkBox::new(Horizontal, 4);
    row.set_hexpand(true);
    entry.set_hexpand(true);
    row.append(entry);
    row.append(&paste);
    if copy {
        row.append(&copy_button(entry));
    }
    row
}

/// Natro Macro's **Status** tab: Status Log, Total/Session Stats and the
/// Discord Integration button.
pub fn build_page(account: u32, config: ConfigRef) -> GtkBox {
    core_status::init_log(account);

    let page = GtkBox::builder()
        .orientation(Horizontal)
        .spacing(10)
        .halign(Start)
        .valign(Start)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .build();

    // Status Log group.
    let (log_frame, log_box) = section("Status Log");
    log_frame.set_size_request(440, 260);
    let initial = config.borrow().status.clone();
    let reverse = CheckButton::with_label("Reverse Order");
    reverse.set_active(initial.log_reverse);
    reverse.set_halign(Start);
    log_box.append(&reverse);

    let log_label = Label::new(None);
    log_label.set_xalign(0.0);
    log_label.set_yalign(0.0);
    log_label.set_hexpand(true);
    log_label.set_vexpand(true);
    log_label.set_lines(15);
    log_label.set_wrap(false);
    log_label.set_selectable(false);
    log_label.set_size_request(420, 215);
    log_box.append(&log_label);

    let refresh_log = {
        let log_label = log_label.clone();
        let reverse = reverse.clone();
        Rc::new(move || {
            let mut lines = core_status::read_log(account);
            if reverse.is_active() {
                lines.reverse();
            }
            log_label.set_text(&lines.join("\n"));
        })
    };
    refresh_log();

    {
        let config = Rc::clone(&config);
        let refresh_log = Rc::clone(&refresh_log);
        reverse.connect_toggled(move |check| {
            let active = check.is_active();
            mutate_status(&config, account, |status| {
                status.log_reverse = active;
            });
            let status = config.borrow().status.clone();
            let display = saved_display(account).unwrap_or_default();
            core_status::record_status(
                account,
                &display,
                &status,
                "GUI",
                if active {
                    "Status Log Reversed"
                } else {
                    "Status Log NOT Reversed"
                },
            );
            refresh_log();
        });
    }

    let right = GtkBox::new(Vertical, 10);
    right.set_size_request(440, -1);

    // Stats group.
    let (stats_frame, stats_box) = section("Stats");
    let grid = Grid::builder().column_spacing(14).row_spacing(6).build();
    let total_heading = Label::new(Some("Total"));
    let session_heading = Label::new(Some("Session"));
    let reset = Button::with_label("Reset");
    reset.set_tooltip_text(Some("Reset total statistics"));
    grid.attach(&total_heading, 0, 0, 1, 1);
    grid.attach(&reset, 1, 0, 1, 1);
    grid.attach(&session_heading, 2, 0, 1, 1);

    let total_label = Label::new(None);
    total_label.set_xalign(0.0);
    total_label.set_yalign(0.0);
    total_label.set_width_chars(20);
    let session_label = Label::new(None);
    session_label.set_xalign(0.0);
    session_label.set_yalign(0.0);
    session_label.set_width_chars(20);
    grid.attach(&total_label, 0, 1, 1, 1);
    grid.attach(&session_label, 2, 1, 1, 1);
    stats_box.append(&grid);

    let refresh_stats = {
        let total_label = total_label.clone();
        let session_label = session_label.clone();
        let config = Rc::clone(&config);
        Rc::new(move || {
            if let Some(disk) = GatherConfig::load_settings(account) {
                config.borrow_mut().status.copy_runtime_from(&disk.status);
            }
            let status = config.borrow().status.clone();
            let (total, session) = status.stats_strings(now_unix());
            total_label.set_text(&total);
            session_label.set_text(&session);
        })
    };
    refresh_stats();

    {
        let config = Rc::clone(&config);
        let refresh_stats = Rc::clone(&refresh_stats);
        reset.connect_clicked(move |_| {
            mutate_status(&config, account, StatusConfig::reset_total);
            refresh_stats();
        });
    }

    // Discord Integration group.
    let (discord_frame, discord_box) = section("Discord Integration");
    let discord_button = Button::with_label("Change Discord Settings");
    discord_button.set_hexpand(true);
    let config_for_dialog = Rc::clone(&config);
    discord_button.connect_clicked(move |button| {
        let parent = button.root().and_downcast::<Window>();
        open_discord_dialog(parent.as_ref(), account, Rc::clone(&config_for_dialog));
    });
    discord_box.append(&discord_button);

    right.append(&stats_frame);
    right.append(&discord_frame);
    page.append(&log_frame);
    page.append(&right);

    // Poll the helper's status log and statistics. Natro's stats monitor ticks
    // continuously while the macro is running.
    {
        let refresh_log = Rc::clone(&refresh_log);
        let refresh_stats = Rc::clone(&refresh_stats);
        let ticks = Rc::new(Cell::new(0_u32));
        glib::timeout_add_local(std::time::Duration::from_millis(250), move || {
            refresh_log();
            let tick = ticks.get().wrapping_add(1);
            ticks.set(tick);
            if tick.is_multiple_of(4) {
                refresh_stats();
            }
            glib::ControlFlow::Continue
        });
    }

    page
}

fn open_discord_dialog(parent: Option<&Window>, account: u32, config: ConfigRef) {
    let initial = config.borrow().status.clone();
    let window = Window::builder()
        .title(if initial.discord_mode == DiscordMode::Webhook {
            "Discord Settings - Webhook Mode"
        } else {
            "Discord Settings - Bot Mode"
        })
        .modal(true)
        .default_width(560)
        .default_height(680)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }

    let outer = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .build();

    let top_row = GtkBox::new(Horizontal, 10);
    let enable = status_check(
        "Enable Discord Integration",
        initial.discord_check,
        &config,
        account,
        |status, value| status.discord_check = value,
    );
    top_row.append(&enable);
    let mode_button = Button::with_label(match initial.discord_mode {
        DiscordMode::Webhook => "Switch to Bot Mode",
        DiscordMode::Bot => "Switch to Webhook Mode",
    });
    top_row.append(&mode_button);
    outer.append(&top_row);

    let scroll = ScrolledWindow::builder()
        .vexpand(true)
        .hexpand(true)
        .build();
    let content = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(4)
        .margin_end(4)
        .build();
    scroll.set_child(Some(&content));
    outer.append(&scroll);

    // Webhook / bot credentials.
    let (cred_frame, cred_box) = section("Connection");
    let credential_label = Label::new(Some(match initial.discord_mode {
        DiscordMode::Webhook => "Webhook URL:",
        DiscordMode::Bot => "Bot Token:",
    }));
    credential_label.set_halign(Start);
    cred_box.append(&credential_label);
    let credential_entry = Entry::new();
    credential_entry.set_hexpand(true);
    credential_entry.set_text(match initial.discord_mode {
        DiscordMode::Webhook => &initial.webhook,
        DiscordMode::Bot => &initial.bot_token,
    });
    let mode_syncing = Rc::new(Cell::new(false));
    {
        let config = Rc::clone(&config);
        let mode_syncing = Rc::clone(&mode_syncing);
        credential_entry.connect_changed(move |entry| {
            if mode_syncing.get() {
                return;
            }
            let text = entry.text().to_string();
            mutate_status(&config, account, |status| match status.discord_mode {
                DiscordMode::Webhook => status.webhook = text,
                DiscordMode::Bot => status.bot_token = text,
            });
        });
    }
    let credential_buttons = GtkBox::new(Horizontal, 4);
    credential_buttons.set_hexpand(true);
    credential_entry.set_hexpand(true);
    credential_buttons.append(&credential_entry);
    {
        let paste = Button::with_label("Paste");
        let entry = credential_entry.clone();
        let parent = window.clone();
        let config = Rc::clone(&config);
        paste.connect_clicked(move |_| {
            let Some(display) = gtk::gdk::Display::default() else {
                return;
            };
            let entry = entry.clone();
            let parent = parent.clone();
            let config = Rc::clone(&config);
            display
                .clipboard()
                .read_text_async(None::<&gtk::gio::Cancellable>, move |result| {
                    let Ok(Some(text)) = result else {
                        return;
                    };
                    let mode = config.borrow().status.discord_mode;
                    let valid = match mode {
                        DiscordMode::Webhook => core_status::validate_webhook(&text),
                        DiscordMode::Bot => core_status::validate_bot_token(&text),
                    };
                    match valid {
                        Some(valid) => entry.set_text(&valid),
                        None => show_message(
                            Some(&parent),
                            match mode {
                                DiscordMode::Webhook => "Invalid Discord Webhook Link!",
                                DiscordMode::Bot => "Invalid Discord Bot Token!",
                            },
                            match mode {
                                DiscordMode::Webhook => {
                                    "Make sure your link is copied directly from Discord."
                                }
                                DiscordMode::Bot => {
                                    "Make sure your bot token is copied directly from Discord."
                                }
                            },
                        ),
                    }
                });
        });
        credential_buttons.append(&paste);
        credential_buttons.append(&copy_button(&credential_entry));
    }
    cred_box.append(&credential_buttons);

    // Bot-only channel fields.
    let bot_box = GtkBox::new(Vertical, 6);
    {
        let row = GtkBox::new(Horizontal, 6);
        let check = status_check(
            "Main Channel ID:",
            initial.main_channel_check,
            &config,
            account,
            |status, value| status.main_channel_check = value,
        );
        let entry = Entry::new();
        entry.set_text(&initial.main_channel_id);
        entry.set_hexpand(true);
        {
            let config = Rc::clone(&config);
            entry.connect_changed(move |entry| {
                let text = entry.text().to_string();
                mutate_status(&config, account, |status| status.main_channel_id = text);
            });
        }
        let buttons = entry_with_buttons(
            Some(&window),
            &entry,
            core_status::validate_channel_id,
            "Invalid Channel ID!",
            "Make sure the channel ID is a valid 17-20 digit Discord ID.",
            false,
        );
        row.append(&check);
        row.append(&buttons);

        let report_row = GtkBox::new(Horizontal, 6);
        let report_check = status_check(
            "Report Channel ID:",
            initial.report_channel_check,
            &config,
            account,
            |status, value| status.report_channel_check = value,
        );
        let report_entry = Entry::new();
        report_entry.set_text(&initial.report_channel_id);
        report_entry.set_hexpand(true);
        {
            let config = Rc::clone(&config);
            report_entry.connect_changed(move |entry| {
                let text = entry.text().to_string();
                mutate_status(&config, account, |status| status.report_channel_id = text);
            });
        }
        let report_buttons = entry_with_buttons(
            Some(&window),
            &report_entry,
            core_status::validate_channel_id,
            "Invalid Channel ID!",
            "Make sure the channel ID is a valid 17-20 digit Discord ID.",
            false,
        );
        report_row.append(&report_check);
        report_row.append(&report_buttons);

        let commands_row = GtkBox::new(Horizontal, 6);
        let commands_label = Label::new(Some("User ID (Commands):"));
        commands_label.set_width_chars(18);
        commands_label.set_halign(Start);
        let commands_entry = status_entry(
            &initial.discord_uid_commands,
            &config,
            account,
            |status, value| status.discord_uid_commands = value,
        );
        let commands_buttons = entry_with_buttons(
            Some(&window),
            &commands_entry,
            core_status::validate_discord_uid,
            "Invalid User ID!",
            "Make sure it is a valid Discord User or Role ID.",
            false,
        );
        commands_row.append(&commands_label);
        commands_row.append(&commands_buttons);

        bot_box.append(&row);
        bot_box.append(&report_row);
        bot_box.append(&commands_row);
    }
    cred_box.append(&bot_box);
    content.append(&cred_frame);

    // Screenshots group.
    let (ss_frame, ss_box) = section("Screenshots");
    let ss_enable = status_check(
        "Enable Screenshots",
        initial.ss_check,
        &config,
        account,
        |status, value| status.ss_check = value,
    );
    ss_box.append(&ss_enable);
    let mut ss_children = Vec::new();
    for (label, value, set) in [
        (
            "Critical",
            initial.critical_ss_check,
            (|status: &mut StatusConfig, value| status.critical_ss_check = value)
                as fn(&mut StatusConfig, bool),
        ),
        ("Amulet", initial.amulet_ss_check, |status, value| {
            status.amulet_ss_check = value
        }),
        ("Machine", initial.machine_ss_check, |status, value| {
            status.machine_ss_check = value
        }),
        ("Balloon", initial.balloon_ss_check, |status, value| {
            status.balloon_ss_check = value
        }),
        ("Vicious Bee", initial.vicious_ss_check, |status, value| {
            status.vicious_ss_check = value
        }),
        ("Death", initial.death_ss_check, |status, value| {
            status.death_ss_check = value
        }),
        ("Planter", initial.planter_ss_check, |status, value| {
            status.planter_ss_check = value
        }),
        ("Honey", initial.honey_ss_check, |status, value| {
            status.honey_ss_check = value
        }),
        (
            "Honey Update",
            initial.honey_update_ss_check,
            |status, value| status.honey_update_ss_check = value,
        ),
    ] {
        let check = status_check(label, value, &config, account, set);
        check.set_sensitive(initial.ss_check);
        ss_box.append(&check);
        ss_children.push(check);
    }
    let ss_debug = status_check(
        "Enable Discord Debugging Screenshots",
        initial.ss_debugging,
        &config,
        account,
        |status, value| status.ss_debugging = value,
    );
    ss_box.append(&ss_debug);
    {
        let children = ss_children.clone();
        ss_enable.connect_toggled(move |check| {
            for child in &children {
                child.set_sensitive(check.is_active());
            }
        });
    }
    content.append(&ss_frame);

    // Pings group.
    let (ping_frame, ping_box) = section("Pings");
    let ping_enable = status_check(
        "Enable Pings",
        initial.critical_check,
        &config,
        account,
        |status, value| status.critical_check = value,
    );
    ping_box.append(&ping_enable);
    let ping_uid_row = GtkBox::new(Horizontal, 6);
    let uid_label = Label::new(Some("User ID:"));
    uid_label.set_width_chars(18);
    uid_label.set_halign(Start);
    let uid_entry = status_entry(&initial.discord_uid, &config, account, |status, value| {
        status.discord_uid = value
    });
    let uid_buttons = entry_with_buttons(
        Some(&window),
        &uid_entry,
        core_status::validate_discord_uid,
        "Invalid User ID!",
        "Make sure it is a valid Discord User or Role ID (start a Role ID with '&').",
        false,
    );
    ping_uid_row.append(&uid_label);
    ping_uid_row.append(&uid_buttons);
    ping_uid_row.set_sensitive(initial.critical_check);
    ping_box.append(&ping_uid_row);
    let mut ping_children = vec![ping_uid_row.clone().upcast::<gtk::Widget>()];
    for (label, value, set) in [
        (
            "Critical Error",
            initial.critical_error_ping_check,
            (|status: &mut StatusConfig, value| status.critical_error_ping_check = value)
                as fn(&mut StatusConfig, bool),
        ),
        (
            "Disconnect",
            initial.disconnect_ping_check,
            |status, value| status.disconnect_ping_check = value,
        ),
        (
            "Game Frozen",
            initial.game_frozen_ping_check,
            |status, value| status.game_frozen_ping_check = value,
        ),
        ("Phantom", initial.phantom_ping_check, |status, value| {
            status.phantom_ping_check = value
        }),
        (
            "Unexpected Death",
            initial.unexpected_death_ping_check,
            |status, value| status.unexpected_death_ping_check = value,
        ),
        (
            "Emergency Balloon",
            initial.emergency_balloon_ping_check,
            |status, value| status.emergency_balloon_ping_check = value,
        ),
    ] {
        let check = status_check(label, value, &config, account, set);
        check.set_sensitive(initial.critical_check);
        ping_box.append(&check);
        ping_children.push(check.upcast::<gtk::Widget>());
    }
    {
        let children = ping_children.clone();
        ping_enable.connect_toggled(move |check| {
            for child in &children {
                child.set_sensitive(check.is_active());
            }
        });
    }
    content.append(&ping_frame);

    // Night detection announcement (Natro keeps its config in [Status]).
    let night_row = GtkBox::new(Horizontal, 6);
    let night_button = Button::with_label("Night Detection Announcement...");
    let config_for_night = Rc::clone(&config);
    let window_for_night = window.clone();
    night_button.connect_clicked(move |_| {
        open_night_dialog(
            Some(&window_for_night),
            account,
            Rc::clone(&config_for_night),
        );
    });
    night_row.append(&night_button);
    content.append(&night_row);

    // Mode switching updates labels, credential field and bot-only fields.
    let refresh_mode = {
        let window = window.clone();
        let mode_button = mode_button.clone();
        let credential_label = credential_label.clone();
        let credential_entry = credential_entry.clone();
        let bot_box = bot_box.clone();
        let config = Rc::clone(&config);
        let mode_syncing = Rc::clone(&mode_syncing);
        Rc::new(move || {
            let status = config.borrow().status.clone();
            match status.discord_mode {
                DiscordMode::Webhook => {
                    window.set_title(Some("Discord Settings - Webhook Mode"));
                    mode_button.set_label("Switch to Bot Mode");
                    credential_label.set_text("Webhook URL:");
                    bot_box.set_visible(false);
                    mode_syncing.set(true);
                    credential_entry.set_text(&status.webhook);
                    mode_syncing.set(false);
                }
                DiscordMode::Bot => {
                    window.set_title(Some("Discord Settings - Bot Mode"));
                    mode_button.set_label("Switch to Webhook Mode");
                    credential_label.set_text("Bot Token:");
                    bot_box.set_visible(true);
                    mode_syncing.set(true);
                    credential_entry.set_text(&status.bot_token);
                    mode_syncing.set(false);
                }
            }
        })
    };
    refresh_mode();
    {
        let config = Rc::clone(&config);
        let refresh_mode = Rc::clone(&refresh_mode);
        mode_button.connect_clicked(move |_| {
            mutate_status(&config, account, |status| {
                status.discord_mode = match status.discord_mode {
                    DiscordMode::Webhook => DiscordMode::Bot,
                    DiscordMode::Bot => DiscordMode::Webhook,
                };
            });
            refresh_mode();
        });
    }
    {
        let settings_box = content.clone();
        settings_box.set_sensitive(initial.discord_check);
        enable.connect_toggled(move |check| {
            settings_box.set_sensitive(check.is_active());
        });
    }

    let close = Button::with_label("Close");
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    outer.append(&close);
    window.set_child(Some(&outer));
    window.present();
}

fn open_night_dialog(parent: Option<&Window>, account: u32, config: ConfigRef) {
    let initial = config.borrow().status.clone();
    let window = Window::builder()
        .title("Announce Night Detection")
        .modal(true)
        .default_width(360)
        .build();
    if let Some(parent) = parent {
        window.set_transient_for(Some(parent));
    }
    let (frame, content) = section("Settings");
    let enabled = status_check(
        "Enabled",
        initial.night_announcement_check,
        &config,
        account,
        |status, value| status.night_announcement_check = value,
    );
    content.append(&enabled);
    let help = Button::with_label("What does this do?");
    {
        let window = window.clone();
        help.connect_clicked(move |_| {
            show_message(
                Some(&window),
                "Announce Night Detection",
                "DESCRIPTION:\nWhen this option is enabled, the macro will send a message to the specified webhook alerting others that night has been detected in your server, allowing them to join and help fight Vicious Bee.\nNOTE: 'Kill Vicious Bee' must be enabled in Collect/Kill tab for night detection to run!\n\nName:\nThis is just what your name will show as, i.e. ___'s Server.\n\nPing ID:\nYou can enter either a User ID or Role ID here. Make sure to start a Role ID with '&'. If this option is not empty, the macro will ping this user/role when it sends the Night Detection message.\n\nWebhook:\nHere, you must enter the destination webhook for Night Detection Announcements.",
            );
        });
    }
    content.append(&help);

    let name_row = GtkBox::new(Horizontal, 6);
    let name_label = Label::new(Some("Name:"));
    name_label.set_width_chars(16);
    name_label.set_halign(Start);
    let name_entry = status_entry_validated(
        &initial.night_announcement_name,
        &config,
        account,
        core_status::validate_night_name,
        |status, value| status.night_announcement_name = value,
    );
    name_row.append(&name_label);
    name_row.append(&name_entry);

    let ping_row = GtkBox::new(Horizontal, 6);
    let ping_label = Label::new(Some("Ping ID:"));
    ping_label.set_width_chars(16);
    ping_label.set_halign(Start);
    let ping_entry = status_entry_validated(
        &initial.night_announcement_ping_id,
        &config,
        account,
        core_status::validate_ping_id,
        |status, value| status.night_announcement_ping_id = value,
    );
    ping_row.append(&ping_label);
    ping_row.append(&ping_entry);

    let webhook_row = GtkBox::new(Horizontal, 6);
    let webhook_label = Label::new(Some("Webhook:"));
    webhook_label.set_width_chars(16);
    webhook_label.set_halign(Start);
    let webhook_entry = Entry::new();
    webhook_entry.set_text(&initial.night_announcement_webhook);
    webhook_entry.set_hexpand(true);
    {
        let config = Rc::clone(&config);
        webhook_entry.connect_changed(move |entry| {
            let text = entry.text().to_string();
            if text.trim().is_empty() {
                mutate_status(&config, account, |status| {
                    status.night_announcement_webhook.clear()
                });
            } else if let Some(valid) = core_status::validate_webhook(&text) {
                mutate_status(&config, account, |status| {
                    status.night_announcement_webhook = valid
                });
            }
        });
    }
    let paste = paste_button(
        Some(window.clone()),
        &webhook_entry,
        core_status::validate_webhook,
        "Invalid Discord Webhook Link!",
        "Make sure your link is copied directly from Discord.",
    );
    webhook_row.append(&webhook_label);
    webhook_row.append(&webhook_entry);
    webhook_row.append(&paste);

    let link_row = GtkBox::new(Horizontal, 6);
    let link_label = Label::new(Some("Server Link:"));
    link_label.set_width_chars(16);
    link_label.set_halign(Start);
    let link_entry = status_entry(&initial.priv_server, &config, account, |status, value| {
        status.priv_server = value
    });
    link_entry.set_placeholder_text(Some("https://www.roblox.com/games/1537690962/..."));
    link_row.append(&link_label);
    link_row.append(&link_entry);

    content.append(&name_row);
    content.append(&ping_row);
    content.append(&webhook_row);
    content.append(&link_row);

    let rows: [&GtkBox; 4] = [&name_row, &ping_row, &webhook_row, &link_row];
    let set_rows_sensitive = {
        let rows = rows.map(Clone::clone);
        move |active: bool| {
            for row in &rows {
                row.set_sensitive(active);
            }
        }
    };
    set_rows_sensitive(initial.night_announcement_check);
    {
        let set_rows_sensitive = set_rows_sensitive.clone();
        enabled.connect_toggled(move |check| set_rows_sensitive(check.is_active()));
    }

    let outer = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(10)
        .margin_end(10)
        .build();
    outer.append(&frame);
    let close = Button::with_label("Close");
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    outer.append(&close);
    window.set_child(Some(&outer));
    window.present();
}
