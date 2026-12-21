use gtk4 as gtk;
use gtk::EditableLabel;

pub fn build_page() -> EditableLabel {
    EditableLabel::builder()
        .editable(true)
        .can_target(true)
        .can_focus(true)
        .focus_on_click(true)
        .margin_end(500)
        .margin_start(100)
        .margin_top(400)
        .margin_bottom(400)
        .build()
}
