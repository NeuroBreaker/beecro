use gtk4::glib;

mod ui;
mod core;

use ui::app;


#[tokio::main]
async fn main() -> glib::ExitCode {
    //let (cmd_tx, cmd_rx) = async_channel::unbounded::<core::UiCommand>();
    //let (ev_tx, ev_rx) = async_channel::unbounded::<core::EngineEvent>();

    //let rt = tokio::runtime::Runtime::new();
    //let handle = rt.spawn(core::run_engine(...));

    app::run()
}
