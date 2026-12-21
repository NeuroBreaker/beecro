use gtk4::glib;

mod ui;
mod core;

use ui::app;


#[tokio::main]
async fn main() -> glib::ExitCode {
    if std::env::args().nth(1).as_deref() == Some("--virtual-click") {
        let _ = core::pointer::left_click();
        return glib::ExitCode::SUCCESS;
    }
    app::run()
}
