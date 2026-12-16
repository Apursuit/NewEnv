use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled,
    assets::IconName,
    component::{Icon, Sizable, Size, progress::Progress, scroll::ScrollableElement},
    div, px,
};

use devhub_core::format_bytes;

use crate::{
    app::{AppData, AppView},
    metrics::SystemMetrics,
    views::Palette,
};

pub fn content(
    metrics: &SystemMetrics,
    data: Option<&AppData>,
    downloads_total: usize,
    downloads_active: usize,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let active = data.map(|data| data.state.active.len()).unwrap_or(0);
    let sites = data.map(|data| data.sites.len()).unwrap_or(0);
    let databases = data
        .map(|data| {
            data.state
                .installed
                .iter()
                .filter(|entry| {
                    matches!(
                        entry.runtime.as_str(),
                        "mysql" | "mariadb" | "postgresql" | "sqlite"
                    )
                })
                .count()
        })
        .unwrap_or(0);
    let downloads_hint = if downloads_active > 0 {
        format!("{downloads_active} 个进行中 · 打开下载管理 →")
    } else {
        "打开下载管理 →".to_string()
    };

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
                .flex_row()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .w(px(32.0))
                        .h(px(32.0))
                        .rounded_md()
                        .bg(palette.info.opacity(0.14))
                        .child(
                            Icon::new(IconName::House)
                                .size(px(18.0))
                                .text_color(palette.info),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xl().child("概览"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child("本机系统状态与常用入口"),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(metric_card(
                    "应用内存",
                    format_bytes(metrics.app_memory),
                    "",
                    None,
                    IconName::MemoryStick,
                    palette.info,
                    palette,
                ))
                .child(metric_card(
                    "CPU 状态",
                    format!("{:.1}%", metrics.cpu_percent),
                    "",
                    Some(metrics.cpu_percent),
                    IconName::Cpu,
                    palette.info,
                    palette,
                ))
                .child(metric_card(
                    "内存状态",
                    format!("{:.1}%", metrics.memory_percent()),
                    &format!(
                        "{} / {}",
                        format_bytes(metrics.memory_used),
                        format_bytes(metrics.memory_total)
                    ),
                    Some(metrics.memory_percent()),
                    IconName::HardDrive,
                    palette.info,
                    palette,
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap_4()
                .child(summary_card(
                    "home-active",
                    "运行时",
                    active.to_string(),
                    "管理运行时 →",
                    IconName::Layers,
                    palette.info,
                    palette,
                    cx.listener(|this, _, _, cx| this.open_environment(cx)),
                ))
                .child(summary_card(
                    "home-sites",
                    "站点",
                    sites.to_string(),
                    "管理站点 →",
                    IconName::Server,
                    palette.success,
                    palette,
                    cx.listener(|this, _, _, cx| this.open_website(cx)),
                ))
                .child(summary_card(
                    "home-databases",
                    "数据库",
                    databases.to_string(),
                    "管理数据库 →",
                    IconName::Database,
                    palette.warning,
                    palette,
                    cx.listener(|this, _, _, cx| this.open_database(cx)),
                ))
                .child(summary_card(
                    "home-downloads",
                    "下载管理",
                    downloads_total.to_string(),
                    &downloads_hint,
                    IconName::Download,
                    palette.muted,
                    palette,
                    cx.listener(|this, _, _, cx| this.open_downloads(cx)),
                )),
        )
}

fn metric_card(
    title: &str,
    value: String,
    detail: &str,
    ratio: Option<f32>,
    icon: IconName,
    tone: Hsla,
    palette: Palette,
) -> AnyElement {
    let bar_tone = match ratio {
        Some(ratio) if ratio >= 85.0 => palette.danger,
        _ => tone,
    };
    let status = match ratio {
        Some(ratio) if ratio >= 85.0 => "高负载",
        Some(_) => "正常",
        None => "运行中",
    };
    let mut inner = div()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(28.0))
                                .h(px(28.0))
                                .rounded_md()
                                .bg(tone.opacity(0.14))
                                .child(Icon::new(icon).size(px(16.0)).text_color(tone)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child(title.to_string()),
                        ),
                )
                .child(
                    div()
                        .px_2()
                        .py_0p5()
                        .rounded_md()
                        .bg(bar_tone.opacity(0.14))
                        .text_xs()
                        .text_color(bar_tone)
                        .child(status),
                ),
        )
        .child(div().text_lg().child(value))
        .child(
            div()
                .h(px(20.0))
                .flex()
                .items_center()
                .text_sm()
                .text_color(palette.muted)
                .child(detail.to_string()),
        );
    if let Some(ratio) = ratio {
        inner = inner.child(
            Progress::new(format!("home-progress-{title}"))
                .value(ratio)
                .color(bar_tone)
                .with_size(Size::Small),
        );
    }

    div()
        .flex_1()
        .min_w(px(200.0))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
        .child(inner)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn summary_card(
    id: &'static str,
    title: &str,
    value: String,
    hint: &str,
    icon: IconName,
    tone: Hsla,
    palette: Palette,
    on_click: impl Fn(&gpui_kit::ClickEvent, &mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .min_w(px(150.0))
        .flex()
        .flex_col()
        .gap_3()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
        .cursor_pointer()
        .hover(|style| {
            style
                .border_color(tone)
                .bg(palette.accent.opacity(0.18))
        })
        .on_click(on_click)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .w(px(26.0))
                                .h(px(26.0))
                                .rounded_md()
                                .bg(tone.opacity(0.14))
                                .child(Icon::new(icon).size(px(15.0)).text_color(tone)),
                        )
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child(title.to_string()),
                        ),
                )
                .child(div().text_xl().child(value)),
        )
        .child(
            div()
                .text_xs()
                .text_color(tone)
                .child(hint.to_string()),
        )
        .into_any_element()
}
