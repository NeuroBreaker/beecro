use gtk4::glib;

mod ui;
mod core;

use ui::app;


#[tokio::main]
async fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--virtual-hold") {
        let duration = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(900);
        let _ = core::pointer::left_hold(duration);
        return glib::ExitCode::SUCCESS;
    }
    app::run()
}
