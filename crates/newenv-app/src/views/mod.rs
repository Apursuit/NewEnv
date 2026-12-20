pub mod about;
pub mod caddy_sites;
pub mod downloads;
pub mod home;
pub mod logs;
pub mod nginx_sites;
pub mod runtimes;
pub mod settings;

pub use runtimes::{Palette, not_initialized};

use gpui_kit::{Div, InteractiveElement, IntoElement, ParentElement, Styled, div, px};

/// Shared semi-transparent scrim used by every modal.
pub fn modal_backdrop(palette: Palette, dialog: impl IntoElement) -> impl IntoElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(palette.scrim)
        .occlude()
        .child(dialog)
}

/// Shared elevated dialog surface for modals.
pub fn modal_dialog(palette: Palette, width: f32, offset: (f32, f32)) -> Div {
    div()
        .relative()
        .left(px(offset.0))
        .top(px(offset.1))
        .w(px(width))
        .max_h(px(680.0))
        .flex()
        .flex_col()
        .gap_3()
        .px_5()
        .pb_5()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
        .shadow_lg()
}
