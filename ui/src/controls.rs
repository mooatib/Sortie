use gpui::{
    AnyView, App, Context, Div, ElementId, Hsla, Render, SharedString, Stateful, Window, div,
    prelude::*,
};

use crate::theme::Palette;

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

pub fn key_hint(palette: Palette, key: &'static str) -> Div {
    div().text_xs().text_color(palette.text_muted).child(key)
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

pub fn hint(text: &'static str) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_window, cx| {
        cx.new(|_| Hint {
            text: SharedString::from(text),
        })
        .into()
    }
}
