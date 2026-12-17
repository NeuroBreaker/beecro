use gtk::{Application, ApplicationWindow, Button, glib, prelude::*};
use gtk4 as gtk;
use tokio::runtime::Handle;

use crate::core::launch::run_box;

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

    let btn_margin = 300;
    let button = Button::builder()
        .label("Start")
        .margin_top(btn_margin)
        .margin_bottom(btn_margin)
        .margin_start(btn_margin)
        .margin_end(btn_margin)
        .build();

    button.connect_clicked(move |_| {
        handle.spawn(async move {
            let result = run_box().await;
            if let Err(e) = result {
                eprintln!("Failed to launch: {}", e);
            }
        });
    });
    window.set_child(Some(&button));

    window.present();
}
