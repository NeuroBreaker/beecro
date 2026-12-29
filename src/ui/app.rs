use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Align::Fill,
    Application, ApplicationWindow, Box as GtkBox, ComboBoxText, EventControllerKey, Label,
    Orientation::{Horizontal, Vertical},
    Stack, StackSwitcher, Window, glib,
    prelude::*,
};
use gtk4 as gtk;

use crate::core::config::{DEFAULT_BASE_SPEED, GatherConfig};
use crate::core::patterns::PatternKind;
use crate::ui::pages::{
    ConfigRef, boost, collect, gather, placeholder_page, planters, settings, timers,
};

const APP_ID: &str = "io.github.beecro";
const ACCOUNT_COUNT: u32 = 6;

pub fn run() -> glib::ExitCode {
    let application = Application::builder().application_id(APP_ID).build();
    application.connect_activate(build_ui);
    application.run()
}

fn build_ui(app: &Application) {
    let window = ApplicationWindow::builder()
        .application(app)
        .default_width(1320)
        .default_height(760)
        .title("Beecro - advanced macro for BSS")
        .build();

    let tab_titles = [
        "Gather",
        "Collect/Kill",
        "Boost",
        "Quests",
        "Planters",
        "Status",
        "Settings",
        "Misc",
        "Credits",
    ];
    let account_stacks: Vec<Stack> = tab_titles
        .iter()
        .map(|_| Stack::builder().visible(true).build())
        .collect();

    let account = ComboBoxText::new();
    let mut sessions = Vec::new();
    let mut configs: Vec<ConfigRef> = Vec::new();
    let mut timer_windows: Vec<Rc<RefCell<Option<Window>>>> = Vec::new();
    for id in 1..=ACCOUNT_COUNT {
        let name = id.to_string();
        account.append(Some(&name), &format!("Account {id}"));

        let config = Rc::new(RefCell::new(
            GatherConfig::load_settings(id).unwrap_or_else(|| {
                GatherConfig::new(
                    id,
                    String::new(),
                    DEFAULT_BASE_SPEED,
                    PatternKind::default(),
                )
            }),
        ));
        configs.push(Rc::clone(&config));
        let timer_window: Rc<RefCell<Option<Window>>> = Rc::new(RefCell::new(None));
        timer_windows.push(Rc::clone(&timer_window));

        let base_speed = Rc::new(Cell::new(config.borrow().base_speed));
        let sensitivity = Rc::new(Cell::new(config.borrow().sensitivity));
        let (gather_page, gather_session) = gather::build_page(
            Rc::clone(&base_speed),
            Rc::clone(&sensitivity),
            id,
            Rc::clone(&config),
        );
        sessions.push(gather_session);

        account_stacks[0].add_named(&gather_page, Some(&name));
        account_stacks[1].add_named(&collect::build_page(id, Rc::clone(&config)), Some(&name));
        account_stacks[2].add_named(&boost::build_page(id, Rc::clone(&config)), Some(&name));
        account_stacks[3].add_named(
            &placeholder_page(
                "Quests",
                "Natro Macro's Quests tab (Black/Brown/Bucko/Riley/Polar quest automation and settings) is not ported yet.",
            ),
            Some(&name),
        );
        account_stacks[4].add_named(
            &planters::build_page(id, Rc::clone(&config), timer_window),
            Some(&name),
        );
        account_stacks[5].add_named(
            &placeholder_page(
                "Status",
                "Natro Macro's Status tab (macro state, status log, statistics and webhook settings) is not ported yet.",
            ),
            Some(&name),
        );
        account_stacks[6].add_named(
            &settings::build_page(base_speed, sensitivity, config, id),
            Some(&name),
        );
        account_stacks[7].add_named(
            &placeholder_page(
                "Misc",
                "Natro Macro's Misc tab (hotkeys, auto clicker, FPS settings and timers options) is not ported yet.",
            ),
            Some(&name),
        );
        account_stacks[8].add_named(
            &placeholder_page(
                "Credits",
                "Beecro - BSS macro for Linux by NeuroBreaker, https://github.com/NeuroBreaker/beecro. Movement, routes and automation logic are adapted from Natro Macro (GPL-3.0), https://github.com/NatroTeam/NatroMacro.",
            ),
            Some(&name),
        );
    }
    account.set_active_id(Some("1"));
    for stack in &account_stacks {
        stack.set_visible_child_name("1");
    }

    let current_account = Rc::new(Cell::new(1_u32));
    let stacks_for_account = account_stacks.clone();
    let current_for_account = Rc::clone(&current_account);
    account.connect_changed(move |combo| {
        if let Some(id) = combo.active_id() {
            for stack in &stacks_for_account {
                stack.set_visible_child_name(&id);
            }
            if let Ok(account) = id.parse::<u32>() {
                current_for_account.set(account);
            }
        }
    });

    let stack = Stack::builder().visible(true).build();
    for (title, account_stack) in tab_titles.iter().zip(account_stacks.iter()) {
        stack.add_titled(account_stack, None, title);
    }

    // Helpers outlive Pause and Stop. Shut them all down only when the
    // application really exits, so no stale virtual devices remain in Sway.
    let sessions = Rc::new(RefCell::new(sessions));
    app.connect_shutdown(move |_| {
        sessions.borrow_mut().clear();
    });

    let account_row = GtkBox::new(Horizontal, 12);
    account_row.append(&Label::new(Some("Account")));
    account_row.append(&account);

    let stack_switcher = StackSwitcher::builder().stack(&stack).build();

    let main_box = GtkBox::builder()
        .orientation(Vertical)
        .spacing(8)
        .hexpand(true)
        .vexpand(true)
        .halign(Fill)
        .valign(Fill)
        .build();

    main_box.append(&account_row);
    main_box.append(&stack_switcher);
    main_box.append(&stack);

    // F5 toggles Natro's separate timers window for the active account.
    let keys = EventControllerKey::new();
    let key_window = window.clone();
    keys.connect_key_pressed(move |_, key, _, _| {
        if key == gtk::gdk::Key::F5 {
            let account = current_account.get();
            let index = account.saturating_sub(1) as usize;
            if let (Some(config), Some(slot)) = (configs.get(index), timer_windows.get(index)) {
                timers::toggle_timer_window(Some(&key_window), account, Rc::clone(config), slot);
            }
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    window.add_controller(keys);

    window.set_child(Some(&main_box));
    window.present();
}
