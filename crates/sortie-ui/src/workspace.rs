//! The main window: left panel, viewer and right panel.

use gpui::{Context, Window, div, prelude::*, px, rgb};

/// Root view of the main window. Three columns; the viewer takes the remaining width.
pub struct SortieWindow;

impl Render for SortieWindow {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_row()
            .size_full()
            .bg(rgb(0x1e1e1e))
            .text_color(rgb(0xdddddd))
            .child(
                div()
                    .w(px(260.))
                    .h_full()
                    .border_r_1()
                    .border_color(rgb(0x333333))
                    .child("Left panel"),
            )
            .child(div().flex_1().h_full().child("Viewer"))
            .child(
                div()
                    .w(px(300.))
                    .h_full()
                    .border_l_1()
                    .border_color(rgb(0x333333))
                    .child("Right panel"),
            )
    }
}
