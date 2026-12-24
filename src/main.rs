use gtk4::glib;

use crate::core::logging;

mod core;
mod ui;

#[tokio::main]
async fn main() -> glib::ExitCode {
    match core::config::GatherConfig::from_args() {
        Ok(Some(config)) => {
            let account = config.account;
            match core::gather::run(config) {
                Ok(()) => glib::ExitCode::SUCCESS,
                Err(error) => {
                    log_error!(account, "gather failed: {error:#}");
                    glib::ExitCode::FAILURE
                }
            }
        }
        Ok(None) => ui::app::run(),
        Err(error) => {
            log_error!(logging::APP, "invalid arguments: {error:#}");
            glib::ExitCode::FAILURE
        }
    }
}
