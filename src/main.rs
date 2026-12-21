use gtk4::glib;

mod ui;
mod core;

use ui::app;


#[tokio::main]
async fn main() -> glib::ExitCode {
    app::run()
}
