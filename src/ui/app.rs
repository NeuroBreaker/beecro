use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gtk::{
    Align::Fill, Application, ApplicationWindow, Box as GtkBox, Orientation::Vertical, Stack,
    StackSwitcher, glib, prelude::*,
};
use gtk4 as gtk;

use crate::ui::pages::{gather, settings};

const APP_ID: &str = "io.github.beecro";

pub fn run() -> glib::ExitCode {
    let application = Application::builder().application_id(APP_ID).build();
    application.connect_activate(build_ui);
    application.run()
}

fn build_ui(app: &Application) {
    let window = ApplicationWindow::builder()
        .application(app)
        .default_width(380)
        .default_height(500)
        .title("Beecro - advanced macro for BSS")
        .build();

    let stack = Stack::builder().visible(true).build();

    let base_speed = Rc::new(Cell::new(crate::core::config::DEFAULT_BASE_SPEED));
    let (gather_page, gather_session) = gather::build_page(Rc::clone(&base_speed));
    stack.add_titled(&gather_page, None, "Gather");
    stack.add_titled(
        &settings::build_page(Rc::clone(&base_speed)),
        None,
        "Settings",
    );

    // The gather helper outlives Pause and Stop. Shut it down only when the
    // application really exits, so no stale virtual devices remain in Sway.
    let session = Rc::new(RefCell::new(Some(gather_session)));
    app.connect_shutdown(move |_| {
        if let Some(session) = session.borrow_mut().take() {
            drop(session);
        }
    });

    let stack_switcher = StackSwitcher::builder().stack(&stack).build();

    let main_box = GtkBox::builder()
        .orientation(Vertical)
        .hexpand(true)
        .vexpand(true)
        .halign(Fill)
        .valign(Fill)
        .css_name(".box")
        .build();

    main_box.append(&stack_switcher);
    main_box.append(&stack);

    window.set_child(Some(&main_box));
    window.present();
}
