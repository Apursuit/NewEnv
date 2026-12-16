//! Minimal read-only Caddy site panel.
//!
//! Stage 1 GUI intentionally does not offer site editing: the CLI is the
//! authoritative way to add/edit/remove sites. This panel shows the generated
//! sites, the running state, and start/reload/stop controls.

use gpui_kit::{
    AnyElement, Context, IntoElement, ParentElement, Styled,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        scroll::ScrollableElement,
    },
    div,
};

use crate::{
    app::AppView,
    views::{Palette, runtimes::InstallProgress},
};

pub fn caddy_website_detail(
    data: &crate::app::AppData,
    runtime: &devhub_core::CaddyRuntime,
    palette: Palette,
    installs: &[InstallProgress<'_>],
    pending_uninstall: Option<(&str, &str)>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let install_root = &data.install_root;
    let store = devhub_core::load_caddy_sites(install_root).unwrap_or_default();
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
    let enabled = devhub_core::active_caddy_version(&data.state).is_some();
    let state_label = match status.state {
        devhub_core::CaddyProcessState::Running => "运行中",
        devhub_core::CaddyProcessState::Stopped => "已停止",
        devhub_core::CaddyProcessState::Error => "异常",
    };

    let mut column = div()
        .flex()
        .flex_col()
        .gap_3()
        .p_5()
        .child(div().text_lg().child("Caddy 站点"))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .child(div().text_sm().child(format!("状态：{state_label}")))
                .child(
                    Button::new("caddy-panel-start")
                        .compact()
                        .secondary()
                        .label("启动")
                        .disabled(!enabled)
                        .on_click(cx.listener(|this, _, _, cx| this.caddy_start(cx))),
                )
                .child(
                    Button::new("caddy-panel-reload")
                        .compact()
                        .secondary()
                        .label("重载")
                        .disabled(!enabled)
                        .on_click(cx.listener(|this, _, _, cx| this.caddy_reload(cx))),
                )
                .child(
                    Button::new("caddy-panel-stop")
                        .compact()
                        .secondary()
                        .label("停止")
                        .disabled(!enabled)
                        .on_click(cx.listener(|this, _, _, cx| this.caddy_stop(cx))),
                ),
        );

    if let Some(error) = &status.last_error {
        column = column.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .child(error.clone()),
        );
    }

    column = column.child(
        div()
            .text_xs()
            .text_color(palette.muted)
            .child("站点的添加、编辑与删除请使用命令 devhub caddy-site add|edit|remove"),
    );

    if store.sites.is_empty() {
        column = column.child(
            div()
                .text_sm()
                .text_color(palette.muted)
                .child("暂无 Caddy 站点"),
        );
    } else {
        for site in &store.sites {
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.border)
                    .p_3()
                    .child(
                        div()
                            .text_sm()
                            .child(format!("{} — {}", site.name, if site.enabled { "启用" } else { "停用" })),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(format!("{}:{}  {}", site.address, site.port, site.root)),
                    ),
            );
        }
    }

    // Keep these parameters referenced; the version list is rendered by the
    // caller via `detail_content` in a future iteration.
    let _ = (installs, pending_uninstall);

    div()
        .size_full()
        .overflow_scrollbar()
        .child(column)
        .into_any_element()
}
