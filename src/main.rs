use gtk4::glib;

mod ui;
mod core;

use ui::app;

const APP_ID: &str = "io.github.beecro";

#[tokio::main]
async fn main() -> glib::ExitCode {
    app::build(APP_ID)
}
