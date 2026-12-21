use gtk4 as gtk;
use gtk::prelude::*;
use gtk::{Button, Box as GtkBox, Orientation::{Horizontal, Vertical}, Align::{Fill, Start, End, Center, Baseline}};
use tokio::runtime::Handle;

use crate::core::launch::run_box;

pub fn build_page(handle: Handle) -> GtkBox {
    let page = GtkBox::builder()
        .orientation(Horizontal)
        .spacing(20)
        .halign(Start)
        .valign(End)
        .vexpand(true)
        .build();

    let start_btn = Button::builder()
        .label("Start")
        .margin_top(500)
        .build();
    //start_btn.connect_clicked();

    let pause_btn = Button::builder()
        .label("Pause")
        .margin_top(500)
        .build();
    //pause_btn.connect_clicked();

    let stop_btn = Button::builder()
        .label("Stop")
        .margin_top(500)
        .build();
    //stop_btn.connect_clicked();
    
    let connect_btn = Button::builder()
        .label("Connect")
        .margin_top(500)
        .build();
    connect_btn.connect_clicked(move |_| start_btn_fn(handle.clone()));

    page.append(&start_btn);
    page.append(&pause_btn);
    page.append(&stop_btn);
    page.append(&connect_btn);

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
