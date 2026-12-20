use devhub_core::{
    php_site,
    site_runtime::{ProcessState, SiteRuntime},
    sites::{self, Site},
};
use gpui_kit::{
    AnyElement, Context, Entity, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled,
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
    div, prelude::FluentBuilder, px,
};

use crate::{
    app::{AppData, AppView},
    views::{Palette, runtimes::version_cmp},
};

pub type VersionSelect = Entity<SelectState<SearchableVec<SharedString>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteFormTab {
    Basic,
    PhpConfig,
}

pub struct SiteFormState {
    pub is_new: bool,
    pub site_id: String,
    pub active_tab: SiteFormTab,
    pub name: Entity<InputState>,
    pub enabled: bool,
    pub listen_address: String,
    pub port: Entity<InputState>,
    pub domains: Entity<InputState>,
    pub root: Entity<InputState>,
    pub index_php: bool,
    pub index_html: bool,
    pub php_enabled: bool,
    pub php_select: VersionSelect,
    pub php_versions: Vec<String>,
    pub fastcgi_port: Option<u16>,
    pub php_memory_limit: Entity<InputState>,
    pub php_upload_max_filesize: Entity<InputState>,
    pub php_post_max_size: Entity<InputState>,
    pub php_max_execution_time: Entity<InputState>,
    pub php_max_input_vars: Entity<InputState>,
    pub php_display_errors: bool,
    pub php_date_timezone: Entity<InputState>,
    pub php_extensions: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct SiteErrorState {
    pub title: String,
    pub message: String,
}

pub struct DeleteSiteState {
    pub site_id: String,
    pub name: String,
}

pub struct NginxSitesView<'a> {
    pub runtime: &'a SiteRuntime,
}

pub fn sites_content(
    data: &AppData,
    palette: Palette,
    view: &NginxSitesView<'_>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let mut root = div()
        .id("nginx-sites-root")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .gap_4();
    root = root.child(nginx_global_status_bar(data, palette, view.runtime, cx));
    root = root.child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .child(
                div()
                    .text_lg()
                    .child(format!("站点 ({})", data.sites.len())),
            )
            .child(
                Button::new("nginx-site-new")
                    .compact()
                    .primary()
                    .label("+ 新建站点")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_site_form(window, cx);
                    })),
            ),
    );

    if let Some(error) = &data.sites_error {
        root = root.child(
            div()
                .text_sm()
                .text_color(palette.danger)
                .child(format!("sites.json 读取失败：{error}")),
        );
    } else if data.sites.is_empty() {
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
                .child(div().text_sm().child("点击右上角「新建站点」创建第一个 Nginx 站点配置")),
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
                .id("nginx-sites-list")
                .children(data.sites.iter().map(|site| site_row(site, palette, cx))),
        );
    }

    root.into_any_element()
}

fn truncate_text(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        text.to_string()
    }
}

fn nginx_global_status_bar(
    data: &AppData,
    palette: Palette,
    runtime: &SiteRuntime,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let active_version = sites::active_nginx_version(&data.state);
    let status = runtime.nginx_status_global(&data.install_root, &data.state);
    let running = status.state == ProcessState::Running;
    let state_color = if active_version.is_none() {
        palette.muted
    } else {
        match status.state {
            ProcessState::Running => palette.success,
            ProcessState::Error => palette.danger,
            ProcessState::Stopped => palette.muted,
        }
    };
    let state_text = if active_version.is_none() {
        "未启用"
    } else {
        status.state.label()
    };
    let mut nginx_versions = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "nginx")
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    nginx_versions.sort_by(|left, right| version_cmp(&right.0, &left.0));
    let has_installed_versions = !nginx_versions.is_empty();
    let dropdown_label = if !has_installed_versions {
        "未安装".to_string()
    } else {
        active_version
            .clone()
            .unwrap_or_else(|| "选择版本".to_string())
    };
    let version_entity = cx.entity().downgrade();
    let menu_versions = nginx_versions.clone();
    let selected_version = active_version.clone();
    let version_dropdown = Button::new("nginx-global-version")
        .compact()
        .secondary()
        .label(dropdown_label)
        .dropdown_caret(true)
        .disabled(nginx_versions.is_empty())
        .dropdown_menu(move |mut menu, _, _| {
            let entity = version_entity.clone();
            for (version, variant) in &menu_versions {
                let checked = selected_version.as_deref() == Some(version.as_str());
                let version_value = version.clone();
                let variant_value = variant.clone();
                let entity = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(version.clone())
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.select_nginx_version(&version_value, &variant_value, cx);
                            });
                        }),
                );
            }
            menu
        });
    let mut left = div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().text_sm().child("Nginx"))
                .child(version_dropdown)
                .child(div().text_xs().text_color(state_color).child(state_text)),
        );
    if active_version.is_none() {
        if has_installed_versions {
            left = left.child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child("请选择已安装的 Nginx 版本"),
            );
        }
    } else if let Some(error) = status.last_error {
        left = left.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(truncate_text(&error, 240)),
        );
    }
    let can_start = active_version.is_some() && !running;
    let can_restart = running;
    let can_stop = running;
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .p_3()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .child(left)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    Button::new("nginx-global-start")
                        .compact()
                        .secondary()
                        .label("启动")
                        .disabled(!can_start)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.start_nginx_global(cx);
                        })),
                )
                .child(
                    Button::new("nginx-global-restart")
                        .compact()
                        .secondary()
                        .label("重启")
                        .disabled(!can_restart)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.restart_nginx_global(cx);
                        })),
                )
                .child(
                    Button::new("nginx-global-stop")
                        .compact()
                        .secondary()
                        .label("停止")
                        .disabled(!can_stop)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.stop_nginx_global(cx);
                        })),
                ),
        )
        .into_any_element()
}

fn clamp_display(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}

fn site_row(site: &Site, palette: Palette, cx: &mut Context<AppView>) -> AnyElement {
    let toggle_id = site.id.clone();
    let toggle_to = !site.enabled;
    let edit_id = site.id.clone();
    let delete_id = site.id.clone();
    let php_summary = if site.php.enabled {
        format!("PHP{}", site.php.version.as_deref().unwrap_or("?"))
    } else {
        "静态站点".to_string()
    };
    let full_name = site.name.clone();
    let root_tooltip = format!("在资源管理器中打开：{}", site.root);
    let root_id = site.id.clone();
    let root_link = div()
        .id(format!("site-root-{}", site.id))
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
            this.open_site_root(&root_id, cx);
        }))
        .child(site.root.clone());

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

    let name_row = div()
        .flex()
        .flex_row()
        .items_center()
        .min_w(px(0.0))
        .gap_2()
        .child(status_square)
        .child(
            div()
                .id(format!("site-name-{}", site.id))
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
        format!("{}:{}", site.listen.address, site.listen.port)
    } else {
        site.domains.join(", ")
    };
    let address_text = clamp_display(&full_address, 21);
    let address = div()
        .id(format!("site-address-{}", site.id))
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
                    Button::new(format!("site-edit-{}", site.id))
                        .compact()
                        .secondary()
                        .label("编辑")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_edit_site_form(&edit_id, window, cx);
                        })),
                )
                .child(
                    Button::new(format!("site-toggle-{}", site.id))
                        .compact()
                        .secondary()
                        .label(if site.enabled { "禁用" } else { "启用" })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_site_enabled(&toggle_id, toggle_to, cx);
                        })),
                )
                .child(
                    Button::new(format!("site-delete-{}", site.id))
                        .compact()
                        .danger()
                        .label("删除")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_delete_site(&delete_id, cx);
                        })),
                ),
        )
        .into_any_element()
}

pub(crate) fn field_row(label: &str, control: impl IntoElement, palette: Palette) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            div()
                .w(px(104.0))
                .flex_shrink_0()
                .text_sm()
                .text_color(palette.muted)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .child(control),
        )
        .into_any_element()
}

pub(crate) fn modal_titlebar(
    id: &str,
    title: String,
    palette: Palette,
    on_close: impl Fn(&mut AppView, &mut Context<AppView>) + 'static,
    cx: &mut Context<AppView>,
) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .border_b_1()
        .border_color(palette.border)
        .child(
            div()
                .id(format!("{id}-drag"))
                .flex()
                .flex_row()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .pt_4()
                .pb_2()
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, _, _| {
                        this.begin_site_modal_drag(
                            f32::from(event.position.x),
                            f32::from(event.position.y),
                        );
                    }),
                )
                .child(div().text_lg().child(title)),
        )
        .child(
            div().flex().items_center().pt_4().pb_2().child(
                Button::new(format!("{id}-close"))
                    .compact()
                    .ghost()
                    .label("×")
                    .on_click(cx.listener(move |this, _, _, cx| on_close(this, cx))),
            ),
        )
        .into_any_element()
}

pub(crate) fn form_modal(
    form: &SiteFormState,
    data: &AppData,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let title = if form.is_new {
        "新建站点"
    } else {
        "编辑站点"
    };
    let selected_php_version = form
        .php_select
        .read(cx)
        .selected_value()
        .map(|value| value.to_string());
    let php_root = selected_php_version
        .as_deref()
        .and_then(|version| sites::installed_runtime_root(&data.state, "php", version));
    let available_extensions = php_root
        .as_deref()
        .map(php_site::available_extensions)
        .unwrap_or_default();
    let mut extension_options = available_extensions.clone();
    for extension in &form.php_extensions {
        if !extension_options.contains(extension) {
            extension_options.push(extension.clone());
        }
    }
    let missing_extensions = if php_root.is_some() {
        form.php_extensions
            .iter()
            .filter(|extension| !available_extensions.contains(extension))
            .cloned()
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    let addr_local = if form.listen_address == "127.0.0.1" {
        Button::new("site-addr-local").compact().primary()
    } else {
        Button::new("site-addr-local").compact().ghost()
    };
    let addr_any = if form.listen_address == "0.0.0.0" {
        Button::new("site-addr-any").compact().primary()
    } else {
        Button::new("site-addr-any").compact().ghost()
    };

    let domains_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div().flex_1().min_w(px(0.0)).child(
                Input::new(&form.domains)
                    .id("site-form-domains")
                    .w_full(),
            ),
        )
        .child(
            Button::new("site-form-open-hosts")
                .compact()
                .secondary()
                .label("修改 hosts")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_hosts_editor(cx);
                })),
        );

    let root_row = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .child(Input::new(&form.root).id("site-form-root").w_full()),
        )
        .child(
            Button::new("site-form-pick-root")
                .compact()
                .secondary()
                .label("选择目录")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.pick_site_root(window, cx);
                })),
        );

    let mut basic_body = div()
        .flex()
        .flex_col()
        .flex_1()
        .gap_3()
        .min_h_0()
        .overflow_y_scrollbar()
        .id("site-form-scroll")
        .child(field_row(
            "名称",
            Input::new(&form.name).id("site-form-name").w_full(),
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
                        |this, _, _, cx| this.set_site_form_address("127.0.0.1", cx),
                    )),
                )
                .child(
                    addr_any.label("0.0.0.0").on_click(cx.listener(
                        |this, _, _, cx| this.set_site_form_address("0.0.0.0", cx),
                    )),
                ),
            palette,
        ))
        .child(field_row(
            "端口",
            Input::new(&form.port).id("site-form-port").w_full(),
            palette,
        ))
        .child(field_row(
            "域名（可选）",
            domains_row,
            palette,
        ))
        .child(field_row("站点目录", root_row, palette))
        .child(field_row(
            "PHP",
            Checkbox::new("site-form-php-enabled")
                .label("启用 PHP")
                .checked(form.php_enabled)
                .on_change(cx.listener(|this, checked, window, cx| {
                    this.toggle_site_form_php(*checked, window, cx);
                })),
            palette,
        ));

    if form.php_enabled {
        basic_body = basic_body
            .child(field_row(
                "PHP 版本",
                Select::new(&form.php_select)
                    .id("site-form-php-version")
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
                    )
                    .into_any_element(),
                palette,
            ));
    }

    basic_body = basic_body.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(palette.muted)
                    .child("入口文件"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_4()
                    .child(
                        Checkbox::new("site-form-index-php")
                            .label("index.php")
                            .checked(form.index_php)
                            .disabled(!form.php_enabled)
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.set_site_form_index_php(*checked, cx);
                            })),
                    )
                    .child(
                        Checkbox::new("site-form-index-html")
                            .label("index.html")
                            .checked(form.index_html)
                            .on_change(cx.listener(|this, checked, _, cx| {
                                this.set_site_form_index_html(*checked, cx);
                            })),
                    ),
            ),
    );

    let tab_bar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .border_b_1()
        .border_color(palette.border)
        .pb_2()
        .child(
            if form.active_tab == SiteFormTab::Basic {
                Button::new("site-form-tab-basic").compact().primary()
            } else {
                Button::new("site-form-tab-basic").compact().ghost()
            }
            .label("基础信息")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_site_form_tab(SiteFormTab::Basic, cx);
            })),
        )
        .child(
            if form.active_tab == SiteFormTab::PhpConfig {
                Button::new("site-form-tab-php").compact().primary()
            } else {
                Button::new("site-form-tab-php").compact().ghost()
            }
            .label("PHP配置")
            .on_click(cx.listener(|this, _, _, cx| {
                this.set_site_form_tab(SiteFormTab::PhpConfig, cx);
            })),
        );

    let content: AnyElement = if form.active_tab == SiteFormTab::Basic {
        basic_body.into_any_element()
    } else {
        let editable = form.php_enabled;
        let no_php_root = editable && php_root.is_none();
        let php_body = div()
            .flex()
            .flex_col()
            .flex_1()
            .gap_3()
            .min_h_0()
            .overflow_y_scrollbar()
            .id("site-form-php-scroll")
            .when(!editable, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(palette.muted)
                        .child("勾选「启用 PHP」后可修改站点 PHP 配置。"),
                )
            })
            .when(no_php_root, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(palette.warning)
                        .child("请先在「基础信息」选择已安装的 PHP 版本。"),
                )
            })
            .child(field_row(
                "内存限制",
                Input::new(&form.php_memory_limit)
                    .id("site-form-php-memory-limit")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(field_row(
                "上传文件大小",
                Input::new(&form.php_upload_max_filesize)
                    .id("site-form-php-upload-max-filesize")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(field_row(
                "POST 大小上限",
                Input::new(&form.php_post_max_size)
                    .id("site-form-php-post-max-size")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(field_row(
                "最大执行时间",
                Input::new(&form.php_max_execution_time)
                    .id("site-form-php-max-execution-time")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(field_row(
                "输入变量上限",
                Input::new(&form.php_max_input_vars)
                    .id("site-form-php-max-input-vars")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(field_row(
                "显示错误",
                Checkbox::new("site-form-php-display-errors")
                    .label("display_errors")
                    .checked(form.php_display_errors)
                    .disabled(!editable)
                    .on_change(cx.listener(|this, checked, _, cx| {
                        this.set_site_form_display_errors(*checked, cx);
                    })),
                palette,
            ))
            .child(field_row(
                "时区",
                Input::new(&form.php_date_timezone)
                    .id("site-form-php-date-timezone")
                    .w_full()
                    .disabled(!editable),
                palette,
            ))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.0))
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(palette.muted)
                                    .child("扩展"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette.muted)
                                    .whitespace_normal()
                                    .child(format!(
                                        "已选 {} 项；扩展目录：{}",
                                        form.php_extensions.len(),
                                        php_root
                                            .as_ref()
                                            .map(|root| root.join("ext").display().to_string())
                                            .unwrap_or_else(|| "-".into())
                                    )),
                            ),
                    )
                    .child(
                        div().flex_shrink_0().child(
                            Button::new("site-form-php-reset")
                                .compact()
                                .secondary()
                                .label("恢复版本默认值")
                                .disabled(!editable || php_root.is_none())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.reset_site_php_config_defaults(window, cx);
                                })),
                        ),
                    ),
            )
            .when(!missing_extensions.is_empty(), |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(palette.danger)
                        .child(format!(
                            "当前 PHP 版本不提供已选扩展：{}",
                            missing_extensions.join("、")
                        )),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when(extension_options.is_empty() && editable && !no_php_root, |this| {
                        this.child(
                            div()
                                .text_xs()
                                .text_color(palette.muted)
                                .child("当前 PHP 版本未发现可用扩展（ext\\php_*.dll）"),
                        )
                    })
                    .children(extension_options.iter().map(|extension| {
                        let checked = form.php_extensions.contains(extension);
                        let toggle_name = extension.clone();
                        div()
                            .w(px(176.0))
                            .child(
                                Checkbox::new(format!("site-form-php-ext-{extension}"))
                                    .label(extension.clone())
                                    .checked(checked)
                                    .disabled(!editable)
                                    .on_change(cx.listener(move |this, checked, _, cx| {
                                        this.toggle_site_form_php_extension(
                                            &toggle_name,
                                            *checked,
                                            cx,
                                        );
                                    })),
                            )
                            .into_any_element()
                    })),
            );
        php_body.into_any_element()
    };

    let dialog = crate::views::modal_dialog(palette, 640.0, modal_offset)
        .h(px(640.0))
        .child(modal_titlebar(
            "site-form",
            title.to_string(),
            palette,
            |this, cx| this.close_site_form(cx),
            cx,
        ))
        .child(tab_bar)
        .child(content)
        .when_some(form.error.as_ref(), |this, error| {
            let long_error = error.contains('\n') || error.chars().count() > 80;
            let error_box: AnyElement = if long_error {
                div()
                    .id("site-form-error")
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
                    .id("site-form-error")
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
            this.child(error_box)
        })
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("site-form-cancel")
                        .compact()
                        .secondary()
                        .label("取消")
                        .on_click(cx.listener(|this, _, _, cx| this.close_site_form(cx))),
                )
                .child(
                    Button::new("site-form-submit")
                        .compact()
                        .primary()
                        .label("保存")
                        .on_click(cx.listener(|this, _, _, cx| this.submit_site_form(cx))),
                ),
        );
    crate::views::modal_backdrop(palette, dialog).into_any_element()
}

pub(crate) fn error_modal(
    error: &SiteErrorState,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let dialog = crate::views::modal_dialog(palette, 680.0, modal_offset)
        .child(modal_titlebar(
            "site-error",
            error.title.clone(),
            palette,
            |this, cx| this.close_site_error(cx),
            cx,
        ))
        .child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child("操作未完成，请查看下方原因。"),
        )
        .child(
            div()
                .id("site-error-scroll")
                .max_h(px(360.0))
                .overflow_y_scrollbar()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(palette.danger)
                .text_xs()
                .font_family("Consolas")
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.message.clone()),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .child(
                    Button::new("site-error-dismiss")
                        .compact()
                        .primary()
                        .label("关闭")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_site_error(cx);
                        })),
                ),
        );
    crate::views::modal_backdrop(palette, dialog).into_any_element()
}

pub(crate) fn delete_modal(
    pending: &DeleteSiteState,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let dialog = crate::views::modal_dialog(palette, 460.0, modal_offset)
        .child(modal_titlebar(
            "site-delete",
            "删除站点".to_string(),
            palette,
            |this, cx| this.cancel_delete_site(cx),
            cx,
        ))
        .child(
            div()
                .text_sm()
                .child(format!(
                    "确定删除站点「{}」吗？将移除其生成的 Nginx 配置和日志目录。",
                    pending.name
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .justify_end()
                .gap_2()
                .child(
                    Button::new("site-delete-cancel")
                        .compact()
                        .secondary()
                        .label("取消")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_delete_site(cx))),
                )
                .child(
                    Button::new("site-delete-confirm")
                        .compact()
                        .danger()
                        .label("确认删除")
                        .on_click(cx.listener(|this, _, _, cx| this.confirm_delete_site(cx))),
                ),
        );
    crate::views::modal_backdrop(palette, dialog).into_any_element()
}
