use gpui::{
    AnyView, App, Context, Div, ElementId, Hsla, Render, SharedString, Stateful, Window, div,
    prelude::*, px, transparent_black,
};

use crate::theme::Palette;

const CHECK_SIZE: f32 = 16.0;

pub const UNAVAILABLE_OPACITY: f32 = 0.4;

pub const ARROW_GLYPH_SIZE: f32 = 32.0;

pub fn button(palette: Palette, id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    if active {
        shape(id, palette.selection)
    } else {
        shape(id, palette.button_bg).hover(|b| b.bg(palette.button_hover))
    }
}

pub fn primary_button(palette: Palette, id: impl Into<ElementId>) -> Stateful<Div> {
    shape(id, palette.primary_bg).hover(|b| b.opacity(0.85))
}

pub fn quiet_button(palette: Palette, id: impl Into<ElementId>) -> Stateful<Div> {
    shape(id, transparent_black()).hover(|b| b.bg(palette.button_hover))
}

pub fn segment(palette: Palette, id: impl Into<ElementId>, active: bool) -> Stateful<Div> {
    if active {
        button(palette, id, true)
    } else {
        quiet_button(palette, id)
    }
}

pub fn segments(palette: Palette) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .gap_0p5()
        .p_0p5()
        .rounded_md()
        .bg(palette.well_bg)
        .border_1()
        .border_color(palette.divider)
}

fn shape(id: impl Into<ElementId>, background: Hsla) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .text_sm()
        .cursor_pointer()
        .bg(background)
}

pub fn popup(palette: Palette) -> Div {
    div()
        .rounded_md()
        .text_sm()
        .text_color(palette.text)
        .bg(palette.dropdown_bg)
        .border_1()
        .border_color(palette.dropdown_border)
}

pub fn menu_row(palette: Palette, id: impl Into<ElementId>, highlighted: bool) -> Stateful<Div> {
    let row = div()
        .id(id)
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer();
    if highlighted {
        row.bg(palette.selection)
    } else {
        row.hover(|row| row.bg(palette.button_hover))
    }
}

pub fn check_column(checked: bool) -> Div {
    div()
        .w(px(CHECK_SIZE))
        .flex_none()
        .when(checked, |column| column.child("✓"))
}

pub fn checkbox(
    palette: Palette,
    id: impl Into<ElementId>,
    checked: bool,
    label: &'static str,
) -> Stateful<Div> {
    menu_row(palette, id, false)
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(CHECK_SIZE))
                .rounded_sm()
                .border_1()
                .border_color(palette.text_muted)
                .bg(palette.well_bg)
                .text_xs()
                .when(checked, |mark| mark.child("✓")),
        )
        .child(div().flex_1().min_w_0().child(label))
}

pub fn key_hint(palette: Palette, key: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .text_xs()
        .text_color(palette.text_muted)
        .child(key.into())
}

pub fn screen_header(palette: Palette, title: &'static str, close: Stateful<Div>) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_none()
        .items_center()
        .justify_between()
        .p_3()
        .border_b_1()
        .border_color(palette.divider)
        .child(div().text_lg().child(title))
        .child(close)
}

struct Hint {
    text: SharedString,
}

impl Render for Hint {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = Palette::current(cx);
        popup(palette).px_2().py_1().child(self.text.clone())
    }
}

pub fn hint(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |_window, cx| cx.new(|_| Hint { text: text.clone() }).into()
}
