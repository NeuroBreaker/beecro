use gtk::{Application, ApplicationWindow, Button, glib, prelude::*};
use gtk4 as gtk;

use crate::core::sandbox::run_box;

pub fn build(app_id: &str) -> glib::ExitCode {
    let application = Application::builder().application_id(app_id).build();

    application.connect_activate(|app| {
        let window = ApplicationWindow::builder()
            .application(app)
            .default_width(320)
            .default_height(200)
            .title("Beecro - advanced macro for BSS")
            .build();

        let button = Button::with_label("Start");
        button.connect_clicked(|_| {
            run_box();
        });
        window.set_child(Some(&button));

        window.present();
    });

    application.run()
}
