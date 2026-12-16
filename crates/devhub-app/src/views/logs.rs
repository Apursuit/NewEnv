use gpui_kit::{
    AnyElement, Context, Entity, Hsla, IntoElement, ParentElement, Styled,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        input::{Input, InputState},
        scroll::ScrollableElement,
    },
    div, px,
    prelude::FluentBuilder,
};

use crate::{app::AppView, views::Palette};

pub fn content(
    logs: &devhub_core::Logs,
    search_input: &Entity<InputState>,
    newest_first: bool,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let query = search_input.read(cx).value().trim().to_lowercase();
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .overflow_hidden()
        .p_6()
        .gap_5()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(div().text_xl().child("日志"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child("应用日志与错误日志分开记录，显示最近 300 行"),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Input::new(search_input)
                                .id("logs-search")
                                .w(px(260.0))
                                .cleanable(true),
                        )
                        .child(
                            Button::new("logs-order")
                                .compact()
                                .secondary()
                                .label(if newest_first {
                                    "最新在前"
                                } else {
                                    "时间正序"
                                })
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_logs_order(cx))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .flex_1()
                .min_h_0()
                .gap_4()
                .child(log_panel(
                    "应用日志",
                    &logs.normal,
                    "logs-normal",
                    false,
                    &query,
                    newest_first,
                    palette,
                    cx,
                ))
                .child(log_panel(
                    "错误日志",
                    &logs.errors,
                    "logs-errors",
                    true,
                    &query,
                    newest_first,
                    palette,
                    cx,
                )),
        )
}

fn parse_log_line(line: &str) -> (Option<&str>, &str, &str) {
    if let Some(rest) = line.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            let timestamp = &rest[..end];
            let rest = rest[end + 1..].trim_start();
            let (level, message) = match rest.split_once(' ') {
                Some((level, message)) => (level, message),
                None => (rest, ""),
            };
            return (Some(timestamp), level, message);
        }
    }
    (None, "", line)
}

fn level_tone(level: &str, errors: bool, palette: Palette) -> Hsla {
    match level.to_ascii_uppercase().as_str() {
        "ERROR" | "FATAL" | "PANIC" => palette.danger,
        "WARN" | "WARNING" => palette.warning,
        "INFO" => palette.info,
        _ if errors => palette.danger,
        _ => palette.muted,
    }
}

fn log_panel(
    title: &str,
    content: &str,
    id: &'static str,
    errors: bool,
    query: &str,
    newest_first: bool,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let total = content.lines().count();
    let mut lines = content
        .lines()
        .filter(|line| query.is_empty() || line.to_lowercase().contains(query))
        .collect::<Vec<_>>();
    if newest_first {
        lines.reverse();
    }
    let matched = lines.len();
    let empty = total == 0;
    let count_label = if query.is_empty() {
        format!("{total} 行")
    } else {
        format!("匹配 {matched} / {total} 行")
    };
    let body = if empty {
        div()
            .text_sm()
            .text_color(palette.muted)
            .child("暂无日志")
            .into_any_element()
    } else if matched == 0 {
        div()
            .text_sm()
            .text_color(palette.muted)
            .child("没有匹配的日志")
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .w_full()
            .min_w(gpui_kit::px(0.0))
            .gap_1()
            .children(lines.into_iter().map(|line| log_line(line, errors, palette)))
            .into_any_element()
    };

    div()
        .flex_1()
        .w_full()
        .min_h_0()
        .min_w(gpui_kit::px(0.0))
        .overflow_hidden()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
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
                                .text_sm()
                                .text_color(palette.muted)
                                .child(title.to_string()),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_md()
                                .bg((if errors { palette.danger } else { palette.info }).opacity(0.12))
                                .text_xs()
                                .text_color(if errors { palette.danger } else { palette.info })
                                .child(count_label),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new(format!("logs-copy-{id}"))
                                .compact()
                                .ghost()
                                .label("复制")
                                .disabled(empty)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.copy_log(errors, cx);
                                })),
                        )
                        .child(
                            Button::new(format!("logs-clear-{id}"))
                                .compact()
                                .ghost()
                                .label("清空")
                                .disabled(empty)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.clear_log(errors, cx);
                                })),
                        )
                        .child(
                            Button::new(format!("logs-refresh-{id}"))
                                .compact()
                                .ghost()
                                .label("刷新")
                                .on_click(cx.listener(|this, _, _, cx| this.reload_logs(cx))),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w(gpui_kit::px(0.0))
                .overflow_x_hidden()
                .overflow_y_scrollbar()
                .id(id)
                .child(body),
        )
        .into_any_element()
}

fn log_line(line: &str, errors: bool, palette: Palette) -> AnyElement {
    let (timestamp, level, message) = parse_log_line(line);
    let tone = level_tone(level, errors, palette);
    let is_error = matches!(
        level.to_ascii_uppercase().as_str(),
        "ERROR" | "FATAL" | "PANIC"
    ) || (errors && level.is_empty());
    let mut row = div()
        .w_full()
        .min_w(px(0.0))
        .flex()
        .flex_row()
        .items_start()
        .gap_2()
        .px_2()
        .py_1()
        .rounded_md()
        .when(is_error, |this| this.bg(palette.danger.opacity(0.07)));

    if let Some(timestamp) = timestamp {
        row = row.child(
            div()
                .w(px(136.0))
                .flex_shrink_0()
                .font_family("Consolas")
                .text_xs()
                .text_color(palette.muted)
                .child(timestamp.to_string()),
        );
    } else {
        row = row.child(div().w(px(136.0)).flex_shrink_0());
    }
    if !level.is_empty() {
        row = row.child(
            div()
                .w(px(52.0))
                .flex_shrink_0()
                .flex()
                .justify_center()
                .rounded_md()
                .bg(tone.opacity(0.14))
                .py_0p5()
                .font_family("Consolas")
                .text_xs()
                .text_color(tone)
                .child(level.to_string()),
        );
    } else {
        row = row.child(div().w(px(52.0)).flex_shrink_0());
    }
    row.child(
        div()
            .flex_1()
            .min_w(px(0.0))
            .whitespace_normal()
            .line_height(gpui_kit::relative(1.5))
            .text_sm()
            .text_color(if is_error {
                palette.danger
            } else {
                palette.foreground
            })
            .child(message.to_string()),
    )
    .into_any_element()
}
