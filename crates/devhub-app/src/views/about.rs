use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    StatefulInteractiveElement, Styled, StyledImage,
    assets::IconName,
    component::{
        Icon,
        button::{Button, ButtonVariants},
        scroll::ScrollableElement,
    },
    div, img, px,
};

use crate::{
    app::{AppData, AppView},
    views::Palette,
};

pub fn content(data: &AppData, palette: Palette, cx: &mut Context<AppView>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .p_6()
        .gap_4()
        .child(
            div()
                .id("about-scroll")
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_5()
                .overflow_y_scrollbar()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xl().child("关于")),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(
                            img("devhub.png")
                                .w(px(72.0))
                                .h(px(72.0))
                                .object_fit(ObjectFit::Contain)
                                .flex_shrink_0(),
                        )
                        .child(div().text_2xl().child("DevHub"))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .id("about-github-link")
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.open_external_url("https://github.com/Apursuit/DevHub", cx);
                                        }))
                                        .child(
                                            Icon::new(IconName::Github)
                                                .size(px(18.0))
                                                .text_color(palette.foreground),
                                        ),
                                )
                                .child(badge(
                                    &format!("v{}", env!("CARGO_PKG_VERSION")),
                                    palette.info,
                                ))
                                .child(
                                    div()
                                        .id("about-license-link")
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .border_1()
                                        .border_color(palette.info)
                                        .bg(palette.info.opacity(0.12))
                                        .text_xs()
                                        .text_color(palette.info)
                                        .cursor_pointer()
                                        .hover(|style| style.text_color(palette.foreground))
                                        .on_click(cx.listener(|this, _, _, cx| this.open_license(false, cx)))
                                        .child("MIT"),
                                ),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child("Rust + GPUI 原生 Windows 开发环境管理器"),
                        ),
                )
                .child(section(
                    "更多",
                    vec![
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(palette.muted)
                                    .child("项目"),
                            )
                            .child(
                                div()
                                    .id("about-project-link")
                                    .text_sm()
                                    .text_color(palette.muted)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_external_url(
                                            "https://github.com/Apursuit/DevHub",
                                            cx,
                                        );
                                    }))
                                    .child("https://github.com/Apursuit/DevHub"),
                            )
                            .into_any_element(),
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap_4()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(palette.muted)
                                    .child("第三方声明"),
                            )
                            .child(
                                div()
                                    .id("about-notices-link")
                                    .text_sm()
                                    .text_color(palette.muted)
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_license(true, cx)
                                    }))
                                    .child("打开"),
                            )
                            .into_any_element(),
                    ],
                    palette,
                ))
                .child(section(
                    "路径",
                    vec![
                        path_row(
                            "install-root",
                            "安装根目录",
                            data.install_root.display().to_string(),
                            palette,
                            cx,
                        ),
                        path_row(
                            "cache",
                            "下载缓存",
                            data.cache_dir.display().to_string(),
                            palette,
                            cx,
                        ),
                        path_row("logs", "日志", data.logs_dir.display().to_string(), palette, cx),
                    ],
                    palette,
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .flex_shrink_0()
                .w_full()
                .child(
                    div()
                        .text_xs()
                        .text_color(palette.muted)
                        .child("© 2026 Apursuit · MIT License"),
                ),
        )
}

/// Section with a muted title above a surface box, matching the settings page.
fn section(title: &str, rows: Vec<AnyElement>, palette: Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(palette.muted)
                .child(title.to_string()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(palette.border)
                .bg(palette.surface)
                .children(rows),
        )
}

fn badge(text: &str, tone: Hsla) -> AnyElement {
    div()
        .px_2()
        .py_0p5()
        .rounded_md()
        .border_1()
        .border_color(tone)
        .bg(tone.opacity(0.12))
        .text_xs()
        .text_color(tone)
        .child(text.to_string())
        .into_any_element()
}

/// Path row with a copy button; long values wrap right-aligned like settings.
fn path_row(
    id: &'static str,
    label: &'static str,
    path: String,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let copy_path = path.clone();
    let open_path = std::path::PathBuf::from(&path);
    div()
        .flex()
        .flex_row()
        .items_start()
        .justify_between()
        .gap_3()
        .child(
            div()
                .w(px(96.0))
                .flex_shrink_0()
                .pt(px(2.0))
                .text_sm()
                .text_color(palette.muted)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .justify_end()
                .text_xs()
                .font_family("Consolas")
                .whitespace_normal()
                .child(path),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(
                    Button::new(format!("about-open-{id}"))
                        .compact()
                        .ghost()
                        .label("打开")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_database_path(&open_path, cx);
                        })),
                )
                .child(
                    Button::new(format!("about-copy-{id}"))
                        .compact()
                        .ghost()
                        .label("复制")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.copy_text(copy_path.clone(), label, cx);
                        })),
                ),
        )
        .into_any_element()
}
