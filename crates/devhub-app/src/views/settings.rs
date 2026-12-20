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
                .child(div().text_xl().child("设置")),
        )
        .child(section_box(
            "PATH",
            palette,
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
                            .child("用户 PATH"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(badge(
                                if path_contains_bin { "已添加" } else { "未添加" },
                                if path_contains_bin {
                                    palette.success
                                } else {
                                    palette.muted
                                },
                            ))
                            .child(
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
                    )
                    .into_any_element(),
                path_row(
                    "path-bin",
                    "NewEnv 目录",
                    data.bin_dir.display().to_string(),
                    palette,
                    cx,
                ),
            ],
        ))
        .child(section_box(
            "缓存",
            palette,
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
                            .child("下载缓存"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(badge(
                                if cache_enabled { "已启用" } else { "已禁用" },
                                if cache_enabled {
                                    palette.success
                                } else {
                                    palette.warning
                                },
                            ))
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
                            ),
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
                            .child("缓存大小"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_family("Consolas")
                                    .child(format_bytes(data.cache_bytes)),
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
                    )
                    .into_any_element(),
                path_row(
                    "cache-dir",
                    "缓存目录",
                    data.install_root.join("cache").display().to_string(),
                    palette,
                    cx,
                ),
            ],
        ))
        .child(runtime_libraries(data, palette, cx))
}

/// Section with a muted title above the surface box.
fn section_box(
    title: &str,
    palette: Palette,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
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
/// opens the official download page; NewEnv never installs them itself.
fn runtime_libraries(
    data: &AppData,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let missing = data.libraries.iter().filter(|lib| !lib.installed).count();
    let summary = if missing == 0 {
        "已装齐，运行时不会因缺少 VC++ 运行库而启动失败".to_string()
    } else {
        format!("有 {missing} 项缺失或版本过旧；点击对应按钮打开官方下载页面，安装后点击「重新检测」")
    };

    let rows = std::iter::once(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_xs()
                    .text_color(palette.muted)
                    .child(summary),
            )
            .child(
                Button::new("runtime-libs-recheck")
                    .compact()
                    .secondary()
                    .label("重新检测")
                    .on_click(cx.listener(|this, _, _, cx| this.recheck_libraries(cx))),
            )
            .into_any_element(),
    )
    .chain(data.libraries.iter().map(|lib| {
        let installed = lib.installed;
        let outdated = lib.outdated;
        let name = lib.name;
        let tone: Hsla = if installed {
            palette.success
        } else if outdated {
            palette.warning
        } else {
            palette.danger
        };
        let mut right = div().flex().flex_row().items_center().gap_2();
        if !installed {
            let url = lib.download_url;
            right = right.child(
                Button::new(format!("runtime-lib-{}", lib.id))
                    .compact()
                    .secondary()
                    .label(if outdated { "更新运行库" } else { "打开下载页" })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_external_url(url, cx);
                    })),
            );
        }
        right = right.child(badge(
            if installed {
                "已安装"
            } else if outdated {
                "版本过旧"
            } else {
                "缺失"
            },
            tone,
        ));
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
            .child(div().text_sm().child(name))
            .child(right)
            .into_any_element()
    }))
    .collect::<Vec<_>>();

    section_box("运行库", palette, rows)
}
