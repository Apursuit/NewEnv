use gpui_kit::{IntoElement, ParentElement, Styled, component::scroll::ScrollableElement, div};

use crate::{app::AppData, views::Palette};

pub fn content(data: &AppData, palette: Palette) -> impl IntoElement {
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
                .child(div().text_xl().child("关于"))
                .child(
                    div()
                        .text_sm()
                        .text_color(palette.muted)
                        .child(format!("DevHub {}", env!("CARGO_PKG_VERSION"))),
                ),
        )
        .child(section(
            "路径",
            vec![
                ("安装根目录", data.install_root.display().to_string()),
                ("bootstrap", data.bootstrap_path.display().to_string()),
                ("state.json", data.state_path.display().to_string()),
                ("bin", data.bin_dir.display().to_string()),
                ("下载缓存", data.cache_dir.display().to_string()),
                ("日志", data.logs_dir.display().to_string()),
            ],
            palette,
        ))
        .child(section(
            "环境",
            vec![
                (
                    "用户 PATH",
                    if data.path_contains_bin {
                        "已添加".to_string()
                    } else {
                        "未添加".to_string()
                    },
                ),
                (
                    "JAVA_HOME",
                    devhub_core::read_java_home()
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| "(未设置)".into()),
                ),
                ("工具链", "stable-x86_64-pc-windows-gnu".to_string()),
                ("界面", "gpui-kit 0.13.0 · GPUI pre 0.3.16".to_string()),
            ],
            palette,
        ))
}

fn section(title: &str, rows: Vec<(&str, String)>, palette: Palette) -> impl IntoElement {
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
                .children(rows.into_iter().map(|(label, value)| {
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
                        .child(div().text_sm().child(value))
                })),
        )
}
