use gpui_kit::{
    AnyElement, Context, Hsla, IntoElement, ParentElement, Styled,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        scroll::ScrollableElement,
    },
    div, px,
};

use devhub_core::format_bytes;

use crate::{
    app::{AppData, AppView},
    views::Palette,
};

pub fn content(data: &AppData, palette: Palette, cx: &mut Context<AppView>) -> impl IntoElement {
    let path_contains_bin = data.path_contains_bin;
    let cache_enabled = data.cache_enabled;
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .overflow_scrollbar()
        .p_6()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_xl().child("设置"))
                .child(
                    div()
                        .text_sm()
                        .text_color(palette.muted)
                        .child("PATH、本地缓存与运行库"),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_box(
                    "PATH",
                    palette,
                    vec![
                        status_row(
                            "用户 PATH",
                            if path_contains_bin { "已添加" } else { "未添加" },
                            if path_contains_bin {
                                palette.success
                            } else {
                                palette.muted
                            },
                            palette,
                        ),
                        path_row(
                            "path-bin",
                            "DevHub 目录",
                            data.bin_dir.display().to_string(),
                            palette,
                            cx,
                        ),
                    ],
                ))
                .child(
                    div().flex().flex_row().justify_end().child(
                        (if path_contains_bin {
                            Button::new("path-remove")
                        } else {
                            Button::new("path-add")
                        })
                        .compact()
                        .secondary()
                        .label(if path_contains_bin {
                            "移除 PATH"
                        } else {
                            "加入 PATH"
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if path_contains_bin {
                                this.remove_path(cx);
                            } else {
                                this.add_path(cx);
                            }
                        })),
                    ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(section_box(
                    "缓存",
                    palette,
                    vec![
                        status_row(
                            "下载缓存",
                            if cache_enabled { "已启用" } else { "已禁用" },
                            if cache_enabled {
                                palette.success
                            } else {
                                palette.warning
                            },
                            palette,
                        ),
                        value_row("缓存大小", format_bytes(data.cache_bytes), palette),
                        path_row(
                            "cache-dir",
                            "缓存目录",
                            data.install_root.join("cache").display().to_string(),
                            palette,
                            cx,
                        ),
                    ],
                ))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cache-toggle")
                                .compact()
                                .secondary()
                                .label(if cache_enabled {
                                    "禁用缓存"
                                } else {
                                    "启用缓存"
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_cache(cx))),
                        )
                        .child(
                            Button::new("cache-clear")
                                .compact()
                                .secondary()
                                .label("清理缓存")
                                .disabled(data.cache_bytes == 0)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.request_clear_cache(cx)
                                })),
                        ),
                ),
        )
        .child(runtime_libraries(data, palette, cx))
        .child(section_box(
            "目录",
            palette,
            vec![
                path_row(
                    "install-root",
                    "安装根目录",
                    data.install_root.display().to_string(),
                    palette,
                    cx,
                ),
                path_row(
                    "logs-dir",
                    "日志目录",
                    data.logs_dir.display().to_string(),
                    palette,
                    cx,
                ),
            ],
        ))
}

fn section_box(title: &str, palette: Palette, rows: Vec<AnyElement>) -> impl IntoElement {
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

fn status_row(label: &str, value: &str, tone: Hsla, palette: Palette) -> AnyElement {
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
                .child(label.to_string()),
        )
        .child(badge(value, tone))
        .into_any_element()
}

fn value_row(label: &str, value: String, palette: Palette) -> AnyElement {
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
                .child(label.to_string()),
        )
        .child(
            div()
                .text_sm()
                .font_family("Consolas")
                .child(value),
        )
        .into_any_element()
}

fn path_row(
    id: &'static str,
    label: &'static str,
    path: String,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let copy_path = path.clone();
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .w(px(96.0))
                .flex_shrink_0()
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
            Button::new(format!("copy-{id}"))
                .compact()
                .ghost()
                .label("复制")
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.copy_text(copy_path.clone(), label, cx);
                })),
        )
        .into_any_element()
}

/// Registry-backed VC++ runtime status. Missing libraries get a button that
/// opens the official download page; DevHub never installs them itself.
fn runtime_libraries(
    data: &AppData,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let missing = data.libraries.iter().filter(|lib| !lib.installed).count();
    let summary = if missing == 0 {
        "已装齐，运行时不会因缺少 VC++ 运行库而启动失败".to_string()
    } else {
        format!("缺失 {missing} 项；点击对应按钮打开官方下载页面，安装后重新进入设置页即可重新检测")
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(div().text_sm().text_color(palette.muted).child("运行库")),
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
                .child(div().text_xs().text_color(palette.muted).child(summary))
                .children(data.libraries.iter().map(|lib| {
                    let url = lib.download_url;
                    let label = if lib.installed { "已安装" } else { "打开下载页" };
                    let installed = lib.installed;
                    let name = lib.name;
                    let tone: Hsla = if installed {
                        palette.success
                    } else {
                        palette.danger
                    };
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(div().text_sm().child(name))
                                .child(badge(
                                    if installed { "已安装" } else { "缺失" },
                                    tone,
                                )),
                        )
                        .child(
                            Button::new(format!("runtime-lib-{}", lib.id))
                                .compact()
                                .secondary()
                                .label(label)
                                .disabled(installed)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.open_external_url(url, cx);
                                })),
                        )
                })),
        )
}
