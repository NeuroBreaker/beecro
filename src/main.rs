use gtk4::glib;

mod ui;
mod core;

use ui::app;


#[tokio::main]
async fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|arg| arg == "--virtual-hold") {
        let duration = args.iter().position(|arg| arg == "--virtual-hold")
            .and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or(900);
        let _ = core::pointer::left_hold(duration);
        return glib::ExitCode::SUCCESS;
    }
    app::run()
}
