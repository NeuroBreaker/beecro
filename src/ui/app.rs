use gtk4 as gtk;
use gtk::{
    Align::Fill, Application, ApplicationWindow, Box as GtkBox, Orientation::Vertical,
    Stack, StackSwitcher, glib, prelude::*,
};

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
        .default_width(320)
        .default_height(260)
        .title("Beecro - advanced macro for BSS")
        .build();

    let stack = Stack::builder().visible(true).build();

    stack.add_titled(&gather::build_page(), None, "Gather");
    stack.add_titled(&settings::build_page(), None, "Settings");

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
