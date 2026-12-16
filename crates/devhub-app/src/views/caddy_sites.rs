//! Caddy website page: header, global status bar and site list.
//!
//! Layout mirrors the Nginx/Tomcat website pages: runtime header with logo, a
//! version dropdown for the global Caddy version, start/restart/stop controls,
//! open config/log helpers and the list of configured sites. Site editing is
//! still done through the CLI (`devhub caddy-site ...`) in stage 1.

use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Styled,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement,
    },
    div, px,
};

use crate::{
    app::{AppData, AppView},
    views::{
        Palette,
        runtimes::{InstallProgress, RuntimeTab, runtime_header, version_cmp},
    },
};

pub fn caddy_website_detail(
    data: &AppData,
    runtime: &devhub_core::CaddyRuntime,
    palette: Palette,
    _installs: &[InstallProgress<'_>],
    _pending_uninstall: Option<(&str, &str)>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .p_6()
        .gap_4()
        .child(runtime_header(RuntimeTab::Caddy))
        .child(caddy_status_bar(data, runtime, palette, cx))
        .child(caddy_sites_list(data, palette))
        .into_any_element()
}

fn caddy_status_bar(
    data: &AppData,
    runtime: &devhub_core::CaddyRuntime,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let install_root = &data.install_root;
    // Status has two sources: the in-memory handle (when started from the GUI)
    // and the CLI pidfile (when started via `devhub caddy-site start`). Show
    // running if either says so, so the GUI reflects CLI-started instances.
    let memory_status = runtime.status();
    let cli_status = devhub_core::caddy_cli_status(install_root);
    let status = if memory_status.state == devhub_core::CaddyProcessState::Running {
        memory_status
    } else if cli_status.state == devhub_core::CaddyProcessState::Running {
        cli_status
    } else if memory_status.state == devhub_core::CaddyProcessState::Error {
        memory_status
    } else {
        cli_status
    };
    let running = status.state == devhub_core::CaddyProcessState::Running;

    let active = data.state.active.get("caddy");
    let has_version = devhub_core::active_caddy_version(&data.state).is_some();
    let (state_text, state_color) = if !has_version {
        ("未启用", palette.muted)
    } else {
        match status.state {
            devhub_core::CaddyProcessState::Stopped => ("已停止", palette.muted),
            devhub_core::CaddyProcessState::Running => ("运行中", palette.success),
            devhub_core::CaddyProcessState::Error => ("异常", palette.danger),
        }
    };

    let mut entries = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "caddy")
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| version_cmp(&right.0, &left.0));

    let label = if entries.is_empty() {
        "未安装".to_string()
    } else {
        active
            .map(|key| key.version.clone())
            .unwrap_or_else(|| "选择 Caddy 版本".to_string())
    };
    let entity = cx.entity().downgrade();
    let menu_entries = entries.clone();
    let selected = active.map(|key| key.version.clone());
    let dropdown_disabled = entries.is_empty() || running;
    let dropdown = Button::new("caddy-global-version")
        .compact()
        .secondary()
        .label(label)
        .dropdown_caret(true)
        .disabled(dropdown_disabled)
        .dropdown_menu(move |mut menu, _, _| {
            let entity = entity.clone();
            for (version, variant) in &menu_entries {
                let checked = selected.as_deref() == Some(version.as_str());
                let version_value = version.clone();
                let variant_value = variant.clone();
                let entity = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(version.clone())
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.select_caddy_version(&version_value, &variant_value, cx);
                            });
                        }),
                );
            }
            menu
        });

    let can_start = has_version && !running;
    let can_restart = has_version && running;
    let can_stop = has_version && running;

    let mut info = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(dropdown)
                .child(
                    div()
                        .text_sm()
                        .text_color(state_color)
                        .child(state_text),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child("站点由命令行 devhub caddy-site 管理；静态站点，HTTP 模式"),
        );

    if let Some(error) = &status.last_error {
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.clone()),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(info)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("caddy-global-start")
                                .compact()
                                .secondary()
                                .label("启动")
                                .disabled(!can_start)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.caddy_start(cx);
                                })),
                        )
                        .child(
                            Button::new("caddy-global-restart")
                                .compact()
                                .secondary()
                                .label("重启")
                                .disabled(!can_restart)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.caddy_restart(cx);
                                })),
                        )
                        .child(
                            Button::new("caddy-global-stop")
                                .compact()
                                .secondary()
                                .label("停止")
                                .disabled(!can_stop)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.caddy_stop(cx);
                                })),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    Button::new("caddy-open-config")
                        .compact()
                        .ghost()
                        .label("打开配置目录")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_caddy_config(cx);
                        })),
                )
                .child(
                    Button::new("caddy-open-logs")
                        .compact()
                        .ghost()
                        .label("打开日志")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_caddy_logs(cx);
                        })),
                ),
        )
        .into_any_element()
}

fn caddy_sites_list(data: &AppData, palette: Palette) -> AnyElement {
    let install_root = &data.install_root;
    let store = devhub_core::load_caddy_sites(install_root).unwrap_or_default();

    let mut column = div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .text_color(palette.muted)
                .child(format!("站点（{}）", store.sites.len())),
        );

    if store.sites.is_empty() {
        column = column.child(
            div()
                .text_sm()
                .text_color(palette.muted)
                .child("暂无 Caddy 站点；使用 devhub caddy-site add 添加"),
        );
    } else {
        for site in &store.sites {
            let status_text = if site.enabled { "启用" } else { "停用" };
            let status_color = if site.enabled { palette.success } else { palette.muted };
            let address = if site.domains.is_empty() {
                format!("{}:{}", site.address, site.port)
            } else {
                format!("{}  ({}:{})", site.domains.join(", "), site.address, site.port)
            };
            column = column.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.border)
                    .p_3()
                    .child(
                        div()
                            .text_sm()
                            .flex_shrink_0()
                            .child(site.name.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(status_color)
                            .flex_shrink_0()
                            .child(status_text),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .text_color(palette.muted)
                            .child(address),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_xs()
                            .text_color(palette.muted)
                            .child(site.root.clone()),
                    ),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_scrollbar()
        .child(column)
        .into_any_element()
}
