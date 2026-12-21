use gtk4::glib;

mod core;
mod ui;

#[tokio::main]
async fn main() -> glib::ExitCode {
    match core::config::GatherConfig::from_args() {
        Ok(Some(config)) => match core::gather::run(config) {
            Ok(()) => glib::ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("gather failed: {error:#}");
                glib::ExitCode::FAILURE
            }
        },
        Ok(None) => ui::app::run(),
        Err(error) => {
            eprintln!("invalid arguments: {error:#}");
            glib::ExitCode::FAILURE
        }
    }
}
