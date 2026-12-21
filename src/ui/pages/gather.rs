use gtk4 as gtk;
use gtk::prelude::*;
use gtk::{Button, Box as GtkBox, Label, Orientation::{Horizontal, Vertical}, Align::{Start, End}};
use std::sync::{Arc, Mutex};
use tokio::task::JoinHandle;
use tokio::time::{sleep, Duration};
use tokio::runtime::Handle;
use std::env;

use crate::core::launch::{run_box, saved_socket};
use crate::core::ipc::exec_in_sway;

pub fn build_page(handle: Handle) -> GtkBox {
    let task: Arc<Mutex<Option<JoinHandle<()>>>> = Arc::new(Mutex::new(None));
    let page = GtkBox::builder()
        .orientation(Vertical)
        .spacing(20)
        .halign(Start)
        .valign(End)
        .margin_top(24)
        .margin_start(24)
        .margin_end(24)
        .margin_bottom(24)
        .vexpand(true)
        .build();

    let status = Label::new(Some("Stopped"));
    status.set_halign(Start);

    let start_btn = Button::builder()
        .label("Start")
        .margin_top(12)
        .build();

    let pause_btn = Button::builder()
        .label("Pause")
        .margin_top(12)
        .build();

    let stop_btn = Button::builder()
        .label("Stop")
        .margin_top(12)
        .build();
    
    let connect_btn = Button::builder()
        .label("Connect")
        .margin_top(12)
        .build();
    let connect_handle = handle.clone();
    connect_btn.connect_clicked(move |_| start_btn_fn(connect_handle.clone()));

    let start_task = Arc::clone(&task);
    let start_status = status.clone();
    let start_handle = handle.clone();
    start_btn.connect_clicked(move |_| {
        let mut current = start_task.lock().expect("gather task mutex");
        if current.is_some() {
            start_status.set_text("Already gathering");
            return;
        }
        start_status.set_text("Gathering");
        *current = Some(start_handle.spawn(async move {
            // Conservative defaults for a rectangular field. They are expressed
            // as short key taps so the loop never relies on the active window
            // retaining a key-down event after cancellation.
            let mut direction = false;
            let mut row = 0u8;
            loop {
                let movement = if direction { "a" } else { "d" };
                let socket = match saved_socket() { Some(s) => s, None => break };
                let _ = exec_in_sway(&socket, "swaymsg '[app_id=\"mocktail\"] focus'");
                let result = tokio::task::spawn_blocking(move || exec_in_sway(&socket, &format!("wtype -- {movement}"))).await;
                if result.is_err() {
                    break;
                }
                sleep(Duration::from_millis(350)).await;
                let socket = match saved_socket() { Some(s) => s, None => break };
                let result = tokio::task::spawn_blocking(move || exec_in_sway(&socket, "wtype -- w")).await;
                if result.is_err() { break; }
                if let Some(socket) = saved_socket() {
                    if let Ok(exe) = env::current_exe() {
                        let command = format!("{} --virtual-hold 1000", exe.display());
                        let _ = exec_in_sway(&socket, &command);
                    }
                }
                row = row.wrapping_add(1);
                if row % 3 == 0 {
                    // Briefly step inward before reversing horizontal travel.
                    let socket = match saved_socket() { Some(s) => s, None => break };
                    let key = if row % 6 == 0 { "s" } else { "w" };
                    let _ = tokio::task::spawn_blocking(move || exec_in_sway(&socket, &format!("wtype -- {key}"))).await;
                    direction = !direction;
                }
                sleep(Duration::from_millis(350)).await;
            }
        }));
    });

    let pause_task = Arc::clone(&task);
    let pause_status = status.clone();
    pause_btn.connect_clicked(move |_| {
        if let Some(job) = pause_task.lock().expect("gather task mutex").take() {
            job.abort();
            pause_status.set_text("Paused");
        }
    });

    let stop_task = Arc::clone(&task);
    let stop_status = status.clone();
    stop_btn.connect_clicked(move |_| {
        if let Some(job) = stop_task.lock().expect("gather task mutex").take() {
            job.abort();
        }
        stop_status.set_text("Stopped");
    });

    let controls = GtkBox::new(Horizontal, 12);
    controls.append(&start_btn);
    controls.append(&pause_btn);
    controls.append(&stop_btn);
    controls.append(&connect_btn);
    page.append(&status);
    page.append(&controls);

    page
}

fn start_btn_fn(handle: Handle) {
    handle.spawn(async move {
        let result = run_box().await;
        if let Err(e) = result {
            eprintln!("Failed to launch: {}", e);
        }
    });
}
