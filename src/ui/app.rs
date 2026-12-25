use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Align::Fill,
    Application, ApplicationWindow, Box as GtkBox, ComboBoxText, Label,
    Orientation::{Horizontal, Vertical},
    Stack, StackSwitcher, glib,
    prelude::*,
};
use gtk4 as gtk;

use crate::core::config::{DEFAULT_BASE_SPEED, GatherConfig};
use crate::core::patterns::PatternKind;
use crate::ui::pages::{gather, planters, settings};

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
        .default_width(680)
        .default_height(760)
        .title("Beecro - advanced macro for BSS")
        .build();

    let stack = Stack::builder().visible(true).build();
    let gather_accounts = Stack::builder().visible(true).build();
    let planters_accounts = Stack::builder().visible(true).build();
    let settings_accounts = Stack::builder().visible(true).build();

    let account = ComboBoxText::new();
    let mut sessions = Vec::new();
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
        let base_speed = Rc::new(Cell::new(config.borrow().base_speed));
        let sensitivity = Rc::new(Cell::new(config.borrow().sensitivity));
        let (gather_page, gather_session) = gather::build_page(
            Rc::clone(&base_speed),
            Rc::clone(&sensitivity),
            id,
            Rc::clone(&config),
        );
        gather_accounts.add_named(&gather_page, Some(&name));
        sessions.push(gather_session);
        planters_accounts.add_named(&planters::build_page(id, Rc::clone(&config)), Some(&name));
        settings_accounts.add_named(
            &settings::build_page(base_speed, sensitivity, config, id),
            Some(&name),
        );
    }
    account.set_active_id(Some("1"));
    gather_accounts.set_visible_child_name("1");
    planters_accounts.set_visible_child_name("1");
    settings_accounts.set_visible_child_name("1");

    let gather_for_account = gather_accounts.clone();
    let planters_for_account = planters_accounts.clone();
    let settings_for_account = settings_accounts.clone();
    account.connect_changed(move |combo| {
        if let Some(id) = combo.active_id() {
            gather_for_account.set_visible_child_name(&id);
            planters_for_account.set_visible_child_name(&id);
            settings_for_account.set_visible_child_name(&id);
        }
    });

    stack.add_titled(&gather_accounts, None, "Gather");
    stack.add_titled(&planters_accounts, None, "Planters");
    stack.add_titled(&settings_accounts, None, "Settings");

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

    window.set_child(Some(&main_box));
    window.present();
}
