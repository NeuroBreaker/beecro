use gtk4 as gtk;
use gtk::{
    Align::Fill, Application, ApplicationWindow, Box as GtkBox, Orientation::Vertical,
    Stack, StackSwitcher, glib, prelude::*,
};
use tokio::runtime::Handle;

use crate::ui::pages::{gather, settings};

const APP_ID: &str = "io.github.beecro";

pub fn run() -> glib::ExitCode {
    let application = Application::builder().application_id(APP_ID).build();

    let handle = Handle::current();
    application.connect_activate(move |app| build_ui(app, handle.clone()));

    application.run()
}

fn build_ui(app: &Application, handle: Handle) {
    let window = ApplicationWindow::builder()
        .application(app)
        .default_width(220)
        .default_height(200)
        .title("Beecro - advanced macro for BSS")
        .build();

    let stack = Stack::builder().visible(true).build();

    let gather_page = gather::build_page(handle);
    let settings_page = settings::build_page();

    stack.add_titled(&gather_page, None, "Gather");
    stack.add_titled(&settings_page, None, "Settings");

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
