//! Surfaces for the header, composer and status pills, like Messages.

use gpui_kit::*;

use crate::theme::Theme;

/// A solid surface with a hairline border.
pub fn surface<E: Styled>(el: E, theme: &Theme) -> E {
    el.bg(theme.surface_bg).border_1().border_color(theme.surface_border)
}

/// Feedback for what can be clicked: `hover` under the pointer, stronger from the moment
/// the button goes down until it's let go.
pub trait Pressable: StatefulInteractiveElement + InteractiveElement {
    fn pressable(self, hover: Hsla) -> Self {
        let pressed = Hsla { a: (hover.a * 2.4).min(1.), ..hover };
        self.hover(move |s| s.bg(hover)).active(move |s| s.bg(pressed))
    }
}

impl<E: StatefulInteractiveElement> Pressable for E {}

/// Round button with a hairline border (the "+" next to the composer).
pub fn round_button(id: &'static str, size: f32, theme: &Theme) -> Stateful<Div> {
    let hover = theme.search_bg;
    surface(div().id(id), theme)
        .flex_none()
        .size(px(size))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .pressable(hover)
        .cursor_pointer()
}

/// The bars' background where there is no Liquid Glass. Make it the parent's first child so the
/// parent's own content draws on top.
pub fn bar(tint: Hsla) -> impl IntoElement {
    div().absolute().inset_0().bg(tint)
}
