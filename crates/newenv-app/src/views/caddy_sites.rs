use newenv_core::CaddySite;
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled,
    component::{
        Disableable,
        button::{Button, ButtonVariants},
        checkbox::Checkbox,
        input::{Input, InputState},
        menu::{DropdownMenu as _, PopupMenuItem},
        scroll::ScrollableElement,
        select::{SearchableVec, Select, SelectState},
        tooltip::Tooltip,
    },
    div, px,
};

use crate::{
    app::{AppData, AppView},
    views::{
        Palette,
        nginx_sites::{field_row, modal_titlebar},
        runtimes::{InstallProgress, RuntimeTab, runtime_header, version_cmp},
    },
};

pub struct CaddyFormState {
    pub is_new: bool,
    pub site_id: String,
    pub name: Entity<InputState>,
    pub enabled: bool,
    pub address: String,
    pub port: Entity<InputState>,
    pub domains: Entity<InputState>,
    pub root: Entity<InputState>,
    pub index: Entity<InputState>,
    pub php_enabled: bool,
    pub php_select: Entity<SelectState<SearchableVec<SharedString>>>,
    pub fastcgi_port: Option<u16>,
    pub php_config: newenv_core::SitePhpConfig,
    pub error: Option<String>,
}

pub struct CaddyDeleteState {
    pub site_id: String,
    pub name: String,
}

pub fn caddy_website_detail(
    data: &AppData,
    runtime: &newenv_core::CaddyRuntime,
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
        .child(caddy_sites_list(data, palette, cx))
        .into_any_element()
}

fn clamp_display(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        text.to_string()
    }
}

fn caddy_status_bar(
    data: &AppData,
    runtime: &newenv_core::CaddyRuntime,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let install_root = &data.install_root;
    let status = runtime.status(install_root);
    let running = status.state == newenv_core::CaddyProcessState::Running;

    let active = data.state.active.get("caddy");
    let has_version = newenv_core::active_caddy_version(&data.state).is_some();
    let (state_text, state_color) = if !has_version {
        ("未启用", palette.muted)
    } else {
        match status.state {
            newenv_core::CaddyProcessState::Stopped => ("已停止", palette.muted),
            newenv_core::CaddyProcessState::Running => ("运行中", palette.success),
            newenv_core::CaddyProcessState::Error => ("异常", palette.danger),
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
            .unwrap_or_else(|| "选择版本".to_string())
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
                .child(div().text_sm().child("Caddy"))
                .child(dropdown)
                .child(div().text_sm().text_color(state_color).child(state_text)),
        );

    if let Some(error) = &status.last_error {
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(clamp_display(error, 240)),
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
        .into_any_element()
}

fn caddy_sites_list(
    data: &AppData,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let store = newenv_core::load_caddy_sites(&data.install_root).unwrap_or_default();

    let mut root = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(div().text_lg().child(format!("站点 ({})", store.sites.len())))
                .child(
                    Button::new("caddy-site-new")
                        .compact()
                        .primary()
                        .label("+ 新建站点")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_new_caddy_form(window, cx);
                        })),
                ),
        );

    if store.sites.is_empty() {
        root = root.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .flex_1()
                .min_h_0()
                .gap_2()
                .text_color(palette.muted)
                .child("还没有站点")
                .child(div().text_sm().child("点击右上角「新建站点」创建第一个 Caddy 站点配置")),
        );
    } else {
        root = root.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .overflow_y_scrollbar()
                .id("caddy-sites-list")
                .children(
                    store
                        .sites
                        .iter()
                        .map(|site| caddy_site_row(site, palette, cx)),
                ),
        );
    }

    root.into_any_element()
}

fn caddy_site_row(
    site: &CaddySite,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let status_square = div()
        .flex_shrink_0()
        .w(px(8.0))
        .h(px(8.0))
        .rounded_md()
        .bg(if site.enabled {
            palette.success
        } else {
            palette.muted
        });

    let full_name = site.name.clone();
    let name_row = div()
        .flex()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap_2()
        .child(status_square)
        .child(
            div()
                .id(format!("caddy-site-name-{}", site.id))
                .flex_1()
                .min_w(px(0.0))
                .truncate()
                .text_sm()
                .tooltip(move |window, cx| {
                    Tooltip::new(SharedString::from(full_name.clone())).build(window, cx)
                })
                .child(site.name.clone()),
        );

    let full_address = if site.domains.is_empty() {
        format!("{}:{}", site.address, site.port)
    } else {
        site.domains.join(", ")
    };
    let address_text = clamp_display(&full_address, 21);
    let address = div()
        .id(format!("caddy-site-address-{}", site.id))
        .w(px(160.0))
        .flex_shrink_0()
        .truncate()
        .font_family("Consolas")
        .text_xs()
        .text_color(palette.muted)
        .tooltip(move |window, cx| {
            Tooltip::new(SharedString::from(full_address.clone())).build(window, cx)
        })
        .child(address_text);

    let root_tooltip = format!("在资源管理器中打开：{}", site.root);
    let root_id = site.id.clone();
    let root_link = div()
        .id(format!("caddy-site-root-{}", site.id))
        .flex_1()
        .min_w(px(0.0))
        .truncate()
        .cursor_pointer()
        .px_1()
        .py_0p5()
        .rounded_md()
        .text_xs()
        .text_color(palette.muted)
        .tooltip(move |window, cx| {
            Tooltip::new(SharedString::from(root_tooltip.clone())).build(window, cx)
        })
        .hover(|style| {
            style
                .bg(palette.accent.opacity(0.18))
                .text_color(palette.foreground)
                .text_decoration_1()
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_caddy_site_root(&root_id, cx);
        }))
        .child(site.root.clone());

    let php_summary = if site.php.enabled {
        format!("PHP{}", site.php.version.as_deref().unwrap_or("?"))
    } else {
        "静态站点".to_string()
    };
    let php_badge = div()
        .w(px(96.0))
        .flex_shrink_0()
        .px_2()
        .py_0p5()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .text_xs()
        .text_color(palette.muted)
        .child(php_summary);

    let meta_row = div()
        .flex()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap_2()
        .child(address)
        .child(php_badge)
        .child(root_link);

    let edit_id = site.id.clone();
    let toggle_id = site.id.clone();
    let delete_id = site.id.clone();
    let toggle_enabled = !site.enabled;
    let toggle_label = if site.enabled { "禁用" } else { "启用" };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap_2()
                .child(name_row)
                .child(meta_row),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .flex_shrink_0()
                .gap_2()
                .child(
                    Button::new(format!("caddy-site-edit-{edit_id}"))
                        .compact()
                        .secondary()
                        .label("编辑")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_edit_caddy_form(&edit_id, window, cx);
                        })),
                )
                .child(
                    Button::new(format!("caddy-site-toggle-{toggle_id}"))
                        .compact()
                        .secondary()
                        .label(toggle_label)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_caddy_enabled(&toggle_id, toggle_enabled, cx);
                        })),
                )
                .child(
                    Button::new(format!("caddy-site-delete-{delete_id}"))
                        .compact()
                        .danger()
                        .label("删除")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_delete_caddy(&delete_id, cx);
                        })),
                ),
        )
        .into_any_element()
}

pub(crate) fn form_modal(
    form: &CaddyFormState,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let title = if form.is_new { "新建站点" } else { "编辑站点" };

    let addr_local = if form.address == "127.0.0.1" {
        Button::new("caddy-site-addr-local").compact().primary()
    } else {
        Button::new("caddy-site-addr-local").compact().ghost()
    };
    let addr_any = if form.address == "0.0.0.0" {
        Button::new("caddy-site-addr-any").compact().primary()
    } else {
        Button::new("caddy-site-addr-any").compact().ghost()
    };

    let root_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(Input::new(&form.root).id("caddy-site-form-root").w_full()),
        )
        .child(
            Button::new("caddy-site-form-pick-root")
                .compact()
                .secondary()
                .label("选择目录")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.pick_caddy_root(window, cx);
                })),
        );

    let body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_3()
        .min_h_0()
        .overflow_y_scrollbar()
        .id("caddy-site-form-scroll")
        .child(field_row(
            "名称",
            Input::new(&form.name).id("caddy-site-form-name").w_full(),
            palette,
        ))
        .child(field_row(
            "监听地址",
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    addr_local.label("127.0.0.1").on_click(cx.listener(
                        |this, _, _, cx| this.set_caddy_form_address("127.0.0.1", cx),
                    )),
                )
                .child(
                    addr_any.label("0.0.0.0").on_click(cx.listener(
                        |this, _, _, cx| this.set_caddy_form_address("0.0.0.0", cx),
                    )),
                ),
            palette,
        ))
        .child(field_row(
            "端口",
            Input::new(&form.port).id("caddy-site-form-port").w_full(),
            palette,
        ))
        .child(field_row(
            "域名（可选）",
            Input::new(&form.domains).id("caddy-site-form-domains").w_full(),
            palette,
        ))
        .child(field_row("站点目录", root_row, palette))
        .child(field_row(
            "入口文件",
            Input::new(&form.index).id("caddy-site-form-index").w_full(),
            palette,
        ))
        .child(field_row(
            "PHP",
            Checkbox::new("caddy-site-form-php-enabled")
                .label("启用 PHP")
                .checked(form.php_enabled)
                .on_change(cx.listener(|this, checked, _, cx| {
                    this.toggle_caddy_form_php(*checked, cx);
                })),
            palette,
        ));

    let mut body = body;
    if form.php_enabled {
        body = body
            .child(field_row(
                "PHP 版本",
                Select::new(&form.php_select)
                    .id("caddy-site-form-php-version")
                    .w_full(),
                palette,
            ))
            .child(field_row(
                "FastCGI 地址",
                div().text_sm().child("127.0.0.1").into_any_element(),
                palette,
            ))
            .child(field_row(
                "FastCGI 端口",
                div()
                    .text_sm()
                    .child(
                        form.fastcgi_port
                            .map(|port| port.to_string())
                            .unwrap_or_else(|| "-".into()),
                    ),
                palette,
            ));
    }

    let dialog = crate::views::modal_dialog(palette, 640.0, modal_offset)
        .h(px(560.0))
        .child(modal_titlebar(
            "caddy-site-form",
            title.to_string(),
            palette,
            |this, cx| this.close_caddy_form(cx),
            cx,
        ))
        .child(body);

    let dialog = if let Some(error) = form.error.as_ref() {
        let long_error = error.contains('\n') || error.chars().count() > 80;
        let error_box: AnyElement = if long_error {
            div()
                .id("caddy-site-form-error")
                .max_h(px(180.0))
                .overflow_y_scrollbar()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(palette.danger)
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.clone())
                .into_any_element()
        } else {
            div()
                .id("caddy-site-form-error")
                .flex_shrink_0()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(palette.danger)
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.clone())
                .into_any_element()
        };
        dialog.child(error_box)
    } else {
        dialog
    };

    let dialog = dialog.child(
        div()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .child(
                Button::new("caddy-site-form-cancel")
                    .compact()
                    .secondary()
                    .label("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.close_caddy_form(cx))),
            )
            .child(
                Button::new("caddy-site-form-submit")
                    .compact()
                    .primary()
                    .label("保存")
                    .on_click(cx.listener(|this, _, _, cx| this.submit_caddy_form(cx))),
            ),
    );
    crate::views::modal_backdrop(palette, dialog).into_any_element()
}

pub(crate) fn delete_modal(
    pending: &CaddyDeleteState,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let dialog = crate::views::modal_dialog(palette, 460.0, modal_offset)
        .child(modal_titlebar(
            "caddy-site-delete",
            "删除站点".to_string(),
            palette,
            |this, cx| this.cancel_delete_caddy(cx),
            cx,
        ))
        .child(div().text_sm().child(format!("确定删除站点「{}」吗？", pending.name)))
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("caddy-site-delete-cancel")
                        .compact()
                        .secondary()
                        .label("取消")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_delete_caddy(cx))),
                )
                .child(
                    Button::new("caddy-site-delete-confirm")
                        .compact()
                        .danger()
                        .label("确认删除")
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_delete_caddy(cx))),
                ),
        );
    crate::views::modal_backdrop(palette, dialog).into_any_element()
}
