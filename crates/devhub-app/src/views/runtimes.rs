use std::cmp::Ordering;

use devhub_core::{
    InstalledRuntime, RuntimeKey,
    mariadb_runtime::{MariaDbRuntime, MariaDbState},
    tomcat_runtime::{TomcatRuntime, TomcatState},
};
use gpui_kit::{
    AnyElement, ClipboardItem, Context, Hsla, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    Styled, StyledImage,
    assets::IconName,
    component::{
        Disableable, Sizable, Size,
        button::{Button, ButtonVariants},
        input::Input,
        menu::{DropdownMenu as _, PopupMenuItem},
        progress::Progress,
        scroll::ScrollableElement,
    },
    div, img, px,
};

use crate::{
    app::{AppData, AppView},
    views::nginx_sites::{self, NginxSitesView},
};

#[derive(Clone, Copy)]
pub struct InstallProgress<'a> {
    pub version: &'a str,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub phase: &'a str,
    /// 任务已暂停：仍占用该版本的安装入口，但进度不再增长。
    pub paused: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeTab {
    Php,
    Python,
    Go,
    Java,
    Nginx,
    Tomcat,
    Caddy,
    MariaDb,
    Postgres,
    Sqlite,
    Node,
    MySql,
    LlvmMingw,
}

impl RuntimeTab {
    pub const ALL: [RuntimeTab; 13] = [
        RuntimeTab::Python,
        RuntimeTab::Node,
        RuntimeTab::Java,
        RuntimeTab::Go,
        RuntimeTab::LlvmMingw,
        RuntimeTab::Php,
        RuntimeTab::MySql,
        RuntimeTab::MariaDb,
        RuntimeTab::Postgres,
        RuntimeTab::Sqlite,
        RuntimeTab::Nginx,
        RuntimeTab::Tomcat,
        RuntimeTab::Caddy,
    ];

    pub fn id(self) -> &'static str {
        match self {
            RuntimeTab::Php => "php",
            RuntimeTab::Python => "python",
            RuntimeTab::Go => "go",
            RuntimeTab::Java => "java",
            RuntimeTab::Nginx => "nginx",
            RuntimeTab::Tomcat => "tomcat",
            RuntimeTab::Caddy => "caddy",
            RuntimeTab::MariaDb => "mariadb",
            RuntimeTab::Postgres => "postgresql",
            RuntimeTab::Sqlite => "sqlite",
            RuntimeTab::Node => "nodejs",
            RuntimeTab::MySql => "mysql",
            RuntimeTab::LlvmMingw => "llvm-mingw",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RuntimeTab::Php => "PHP",
            RuntimeTab::Python => "Python",
            RuntimeTab::Go => "Go",
            RuntimeTab::Java => "Java",
            RuntimeTab::Nginx => "Nginx",
            RuntimeTab::Tomcat => "Tomcat",
            RuntimeTab::Caddy => "Caddy",
            RuntimeTab::MariaDb => "MariaDB",
            RuntimeTab::Postgres => "PostgreSQL",
            RuntimeTab::Sqlite => "SQLite",
            RuntimeTab::Node => "Node.js",
            RuntimeTab::MySql => "MySQL",
            RuntimeTab::LlvmMingw => "LLVM MinGW",
        }
    }

    pub(crate) fn logo(self) -> &'static str {
        match self {
            RuntimeTab::Php => "logos/php.png",
            RuntimeTab::Python => "logos/python.png",
            RuntimeTab::Go => "logos/go.png",
            RuntimeTab::Java => "logos/java.png",
            RuntimeTab::Nginx => "logos/nginx.png",
            RuntimeTab::Tomcat => "logos/tomcat.png",
            RuntimeTab::Caddy => "logos/caddy.png",
            RuntimeTab::MariaDb => "logos/mariadb.png",
            RuntimeTab::Postgres => "logos/postgresql.png",
            RuntimeTab::Sqlite => "logos/sqlite.png",
            RuntimeTab::Node => "logos/nodejs.png",
            RuntimeTab::MySql => "logos/mysql.png",
            RuntimeTab::LlvmMingw => "logos/llvm-mingw.png",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tab| tab.id() == id)
    }
}

/// Sidebar domains and secondary-menu groups. `All` backs the top-level
/// "环境" page which lists every runtime grouped by the three domains; the
/// domain variants back the retained "数据库" / "网站" pages and provide the
/// group headings inside the "环境" secondary menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeCategory {
    All,
    Languages,
    Databases,
    Websites,
}

impl RuntimeCategory {
    pub const SECTIONS: [RuntimeCategory; 3] = [
        RuntimeCategory::Languages,
        RuntimeCategory::Databases,
        RuntimeCategory::Websites,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RuntimeCategory::All => "环境",
            RuntimeCategory::Languages => "编程语言",
            RuntimeCategory::Databases => "数据库",
            RuntimeCategory::Websites => "网站",
        }
    }

    pub fn runtimes(self) -> &'static [RuntimeTab] {
        match self {
            RuntimeCategory::All => &RuntimeTab::ALL,
            RuntimeCategory::Languages => &[
                RuntimeTab::Python,
                RuntimeTab::Node,
                RuntimeTab::Java,
                RuntimeTab::Go,
                RuntimeTab::LlvmMingw,
                RuntimeTab::Php,
            ],
            RuntimeCategory::Databases => &[
                RuntimeTab::MySql,
                RuntimeTab::MariaDb,
                RuntimeTab::Postgres,
                RuntimeTab::Sqlite,
            ],
            RuntimeCategory::Websites => &[RuntimeTab::Nginx, RuntimeTab::Tomcat, RuntimeTab::Caddy],
        }
    }

    pub fn first(self) -> RuntimeTab {
        self.runtimes()[0]
    }
}

pub fn default_variant(tab: RuntimeTab) -> &'static str {
    match tab {
        RuntimeTab::Php => "nts-x64",
        RuntimeTab::Python => "embeddable-x64",
        RuntimeTab::Go => "amd64",
        RuntimeTab::Java => "temurin-x64",
        RuntimeTab::Nginx => "windows-x64",
        RuntimeTab::Tomcat => "windows-x64",
        RuntimeTab::Caddy => "windows-x64",
        RuntimeTab::MariaDb => "windows-x64",
        RuntimeTab::Postgres => "windows-x64",
        RuntimeTab::Sqlite => "windows-x64",
        RuntimeTab::Node => "windows-x64",
        RuntimeTab::MySql => "windows-x64",
        RuntimeTab::LlvmMingw => "windows-x64",
    }
}

#[derive(Clone, Copy)]
pub struct Palette {
    pub background: Hsla,
    pub surface: Hsla,
    pub scrim: Hsla,
    pub foreground: Hsla,
    pub border: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub success: Hsla,
    pub info: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
}

/// Tabs in the MariaDB database page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MariaDbTab {
    Connection,
    Config,
    Users,
    Databases,
}

impl MariaDbTab {
    pub const ALL: [MariaDbTab; 4] = [
        MariaDbTab::Connection,
        MariaDbTab::Config,
        MariaDbTab::Users,
        MariaDbTab::Databases,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MariaDbTab::Connection => "连接",
            MariaDbTab::Config => "配置",
            MariaDbTab::Users => "用户",
            MariaDbTab::Databases => "数据库",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            MariaDbTab::Connection => "connection",
            MariaDbTab::Config => "config",
            MariaDbTab::Users => "users",
            MariaDbTab::Databases => "databases",
        }
    }
}

/// Editable state for the MariaDB connection/config/users panel.
pub struct MariaDbUi {
    pub active_tab: MariaDbTab,
    pub show_password: bool,
    pub port_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub bind_address: String,
    pub new_password_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub user_name_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub user_host_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub user_password_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub user_database_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub privileges: String,
    pub users: Vec<devhub_core::mariadb_runtime::MariaDbUser>,
    pub databases: Vec<String>,
    pub error: Option<String>,
}


pub fn content(
    category: RuntimeCategory,
    tab: RuntimeTab,
    data: &AppData,
    palette: Palette,
    installs: &[InstallProgress<'_>],
    pending_uninstall: Option<(&str, &str)>,
    nginx_sites: Option<&NginxSitesView<'_>>,
    tomcat_runtime: Option<&TomcatRuntime>,
    mariadb_runtime: Option<&MariaDbRuntime>,
    mariadb_ui: Option<&MariaDbUi>,
    caddy_runtime: Option<&devhub_core::CaddyRuntime>,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let right: AnyElement = if tab == RuntimeTab::Nginx {
        if let Some(view) = nginx_sites {
            nginx_website_detail(data, palette, installs, pending_uninstall, view, cx)
        } else {
            detail_content(tab, data, palette, installs, pending_uninstall, cx)
                .into_any_element()
        }
    } else if tab == RuntimeTab::Tomcat {
        if let Some(runtime) = tomcat_runtime {
            tomcat_website_detail(
                data,
                palette,
                installs,
                pending_uninstall,
                runtime,
                cx,
            )
        } else {
            detail_content(tab, data, palette, installs, pending_uninstall, cx)
                .into_any_element()
        }
    } else if tab == RuntimeTab::MariaDb && category == RuntimeCategory::Databases {
        if let (Some(runtime), Some(ui)) = (mariadb_runtime, mariadb_ui) {
            mariadb_database_detail(data, palette, runtime, ui, cx)
        } else {
            detail_content(tab, data, palette, installs, pending_uninstall, cx)
                .into_any_element()
        }
    } else if tab == RuntimeTab::Caddy {
        if let Some(runtime) = caddy_runtime {
            crate::views::caddy_sites::caddy_website_detail(
                data,
                runtime,
                palette,
                installs,
                pending_uninstall,
                cx,
            )
        } else {
            detail_content(tab, data, palette, installs, pending_uninstall, cx).into_any_element()
        }
    } else {
        detail_content(tab, data, palette, installs, pending_uninstall, cx)
            .into_any_element()
    };
    div()
        .flex()
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .child(secondary_nav(category, tab, palette, cx))
        .child(
            div()
                .h_full()
                .w(px(1.0))
                .flex_shrink_0()
                .bg(palette.border),
        )
        .child(right)
}

fn secondary_nav(
    category: RuntimeCategory,
    active: RuntimeTab,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let mut nav = div()
        .flex()
        .flex_col()
        .w(px(184.0))
        .flex_shrink_0()
        .h_full()
        .min_h_0()
        .p_3()
        .gap_1()
        .overflow_y_scrollbar()
        .id("runtime-secondary-nav");

    if category == RuntimeCategory::All {
        for section in RuntimeCategory::SECTIONS {
            nav = nav.child(
                div()
                    .px_1()
                    .pt_2()
                    .text_sm()
                    .text_color(palette.muted)
                    .child(section.label()),
            );
            nav = nav.children(
                section
                    .runtimes()
                    .iter()
                    .copied()
                    .map(|tab| secondary_nav_item(tab, active, cx)),
            );
        }
    } else {
        nav = nav.children(
            category
                .runtimes()
                .iter()
                .copied()
                .map(|tab| secondary_nav_item(tab, active, cx)),
        );
    }
    nav
}

fn secondary_nav_item(
    tab: RuntimeTab,
    active: RuntimeTab,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let button = if tab == active {
        Button::new(format!("nav-{}", tab.id())).primary()
    } else {
        Button::new(format!("nav-{}", tab.id())).ghost()
    };
    div()
        .w_full()
        .child(
            button
                .w_full()
                .label(tab.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_runtime(tab, cx);
                })),
        )
        .into_any_element()
}

pub(crate) fn runtime_header(tab: RuntimeTab) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .child(
            img(tab.logo())
                .w(px(24.0))
                .h(px(24.0))
                .object_fit(ObjectFit::Contain)
                .flex_shrink_0(),
        )
        .child(div().text_xl().child(tab.label()))
}

fn versions_section(
    tab: RuntimeTab,
    data: &AppData,
    palette: Palette,
    installs: &[InstallProgress<'_>],
    pending_uninstall: Option<(&str, &str)>,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let installed = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == tab.id())
        .collect::<Vec<_>>();
    let active = data.state.active.get(tab.id());
    let available = data
        .available
        .get(tab.id())
        .map(Vec::as_slice)
        .unwrap_or(&[]);

    let mut rows = available
        .iter()
        .map(|(version, _channel)| {
            let entry = installed
                .iter()
                .find(|entry| entry.version == version.as_str())
                .copied();
            (version.clone(), entry)
        })
        .collect::<Vec<_>>();
    for entry in &installed {
        if !rows.iter().any(|(version, _)| version == &entry.version) {
            rows.push((entry.version.clone(), Some(*entry)));
        }
    }
    rows.sort_by(|(left, _), (right, _)| version_cmp(right, left));

    versions_block(
        tab,
        &rows,
        active,
        palette,
        installs,
        pending_uninstall,
        cx,
    )
    .into_any_element()
}

fn detail_content(
    tab: RuntimeTab,
    data: &AppData,
    palette: Palette,
    installs: &[InstallProgress<'_>],
    pending_uninstall: Option<(&str, &str)>,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .p_6()
        .gap_5()
        .child(runtime_header(tab))
        .child(versions_section(
            tab,
            data,
            palette,
            installs,
            pending_uninstall,
            cx,
        ))
}

fn nginx_website_detail(
    data: &AppData,
    palette: Palette,
    _installs: &[InstallProgress<'_>],
    _pending_uninstall: Option<(&str, &str)>,
    view: &NginxSitesView<'_>,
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
        .child(runtime_header(RuntimeTab::Nginx))
        .child(nginx_sites::sites_content(data, palette, view, cx))
        .into_any_element()
}

fn tomcat_website_detail(
    data: &AppData,
    palette: Palette,
    _installs: &[InstallProgress<'_>],
    _pending_uninstall: Option<(&str, &str)>,
    runtime: &TomcatRuntime,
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
        .child(runtime_header(RuntimeTab::Tomcat))
        .child(tomcat_status_bar(data, palette, runtime, cx))
        .into_any_element()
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

fn tomcat_status_bar(
    data: &AppData,
    palette: Palette,
    runtime: &TomcatRuntime,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let status = runtime.status(&data.state);
    let has_version = status.version.is_some();
    let (state_text, state_color): (&str, Hsla) = if !has_version {
        ("未启用", palette.muted)
    } else {
        match status.state {
            TomcatState::Stopped => ("已停止", palette.muted),
            TomcatState::Starting => ("启动中", palette.info),
            TomcatState::Running => ("运行中", palette.success),
            TomcatState::Error => ("异常", palette.danger),
        }
    };
    let mut tomcat_entries = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "tomcat")
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    tomcat_entries.sort_by(|left, right| version_cmp(&right.0, &left.0));
    let mut java_entries = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "java")
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    java_entries.sort_by(|left, right| version_cmp(&right.0, &left.0));
    let active_java = data.state.active.get("java").map(|key| key.version.clone());
    let can_change_versions =
        !status.has_process && status.state != TomcatState::Starting;

    let tomcat_label = if tomcat_entries.is_empty() {
        "未安装".to_string()
    } else {
        status
            .version
            .clone()
            .unwrap_or_else(|| "选择 Tomcat 版本".to_string())
    };
    let tomcat_entity = cx.entity().downgrade();
    let tomcat_menu_entries = tomcat_entries.clone();
    let selected_tomcat = status.version.clone();
    let tomcat_disabled = tomcat_entries.is_empty() || !can_change_versions;
    let tomcat_dropdown = Button::new("tomcat-global-version")
        .compact()
        .secondary()
        .label(tomcat_label)
        .dropdown_caret(true)
        .disabled(tomcat_disabled)
        .dropdown_menu(move |mut menu, _, _| {
            let entity = tomcat_entity.clone();
            for (version, variant) in &tomcat_menu_entries {
                let checked = selected_tomcat.as_deref() == Some(version.as_str());
                let version_value = version.clone();
                let variant_value = variant.clone();
                let entity = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(version.clone())
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.select_tomcat_version(&version_value, &variant_value, cx);
                            });
                        }),
                );
            }
            menu
        });

    let java_label = if java_entries.is_empty() {
        "未安装".to_string()
    } else {
        active_java
            .clone()
            .unwrap_or_else(|| "选择 Java 版本".to_string())
    };
    let java_entity = cx.entity().downgrade();
    let java_menu_entries = java_entries.clone();
    let selected_java = active_java.clone();
    let java_disabled = java_entries.is_empty() || !can_change_versions;
    let java_dropdown = Button::new("tomcat-global-java")
        .compact()
        .secondary()
        .label(java_label)
        .dropdown_caret(true)
        .disabled(java_disabled)
        .dropdown_menu(move |mut menu, _, _| {
            let entity = java_entity.clone();
            for (version, variant) in &java_menu_entries {
                let checked = selected_java.as_deref() == Some(version.as_str());
                let version_value = version.clone();
                let variant_value = variant.clone();
                let entity = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(version.clone())
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.select_tomcat_java(&version_value, &variant_value, cx);
                            });
                        }),
                );
            }
            menu
        });

    let title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(div().text_sm().child("Tomcat"))
        .child(tomcat_dropdown)
        .child(div().text_sm().child("Java"))
        .child(java_dropdown)
        .child(div().text_xs().text_color(state_color).child(state_text));

    let mut info = div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(title);

    if !has_version {
        let hint = if tomcat_entries.is_empty() {
            "请先在「环境 → Tomcat」安装一个 Tomcat 版本"
        } else {
            "请选择已安装的 Tomcat 版本（安装/删除请到「环境 → Tomcat」）"
        };
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(hint),
        );
    } else {
        info = info.child(
            div()
                .text_xs()
                .text_color(if status.java_error.is_some() {
                    palette.danger
                } else {
                    palette.muted
                })
                .child(format!("需要 {}", status.java_requirement)),
        );
        if let Some(error) = &status.java_error {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.danger)
                    .whitespace_normal()
                    .child(truncate_text(error, 220)),
            );
        }
        if let Some(error) = &status.ports_error {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.danger)
                    .whitespace_normal()
                    .child(truncate_text(error, 220)),
            );
        } else if let (Some(http), Some(shutdown)) = (status.http_port, status.shutdown_port) {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child(format!(
                        "HTTP {http} · Shutdown {shutdown}（只读读取 conf/server.xml）"
                    )),
            );
        }
        if let Some(error) = &status.last_error {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.danger)
                    .whitespace_normal()
                    .child(truncate_text(error, 220)),
            );
        }
    }

    let can_start = has_version
        && status.java_error.is_none()
        && status.ports_error.is_none()
        && !status.has_process
        && status.state != TomcatState::Starting;
    let can_restart = status.has_process
        && matches!(status.state, TomcatState::Running | TomcatState::Starting);
    let can_stop = status.has_process;
    let can_open_dirs = has_version;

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
                            Button::new("tomcat-global-start")
                                .compact()
                                .secondary()
                                .label("启动")
                                .disabled(!can_start)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_tomcat_global(cx);
                                })),
                        )
                        .child(
                            Button::new("tomcat-global-restart")
                                .compact()
                                .secondary()
                                .label("重启")
                                .disabled(!can_restart)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restart_tomcat_global(cx);
                                })),
                        )
                        .child(
                            Button::new("tomcat-global-stop")
                                .compact()
                                .secondary()
                                .label("停止")
                                .disabled(!can_stop)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_tomcat_global(cx);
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
                    Button::new("tomcat-open-webapps")
                        .compact()
                        .ghost()
                        .label("打开 webapps")
                        .disabled(!can_open_dirs)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tomcat_webapps(cx);
                        })),
                )
                .child(
                    Button::new("tomcat-open-conf")
                        .compact()
                        .ghost()
                        .label("打开 conf")
                        .disabled(!can_open_dirs)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tomcat_conf(cx);
                        })),
                )
                .child(
                    Button::new("tomcat-open-logs")
                        .compact()
                        .ghost()
                        .label("打开 logs")
                        .disabled(!can_open_dirs)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.open_tomcat_logs(cx);
                        })),
                ),
        )
        .into_any_element()
}

fn mariadb_database_detail(
    data: &AppData,
    palette: Palette,
    runtime: &MariaDbRuntime,
    ui: &MariaDbUi,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let status = runtime.status(&data.install_root, &data.state);
    let config = devhub_core::mariadb_runtime::load_settings(&data.install_root);
    let running = status.state == MariaDbState::Running;

    let mut tab_bar = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1()
        .border_b_1()
        .border_color(palette.border)
        .pb_2();
    for tab in MariaDbTab::ALL {
        let selected = ui.active_tab == tab;
        let id = format!("mariadb-tab-{}", tab.id());
        let button = if selected {
            Button::new(id).compact().primary()
        } else {
            Button::new(id).compact().ghost()
        };
        tab_bar = tab_bar.child(button.label(tab.label()).on_click(cx.listener(
            move |this, _, window, cx| {
                this.select_mariadb_tab(tab, window, cx);
            },
        )));
    }

    let panel = match ui.active_tab {
        MariaDbTab::Connection => mariadb_connection_panel(&status, &config, ui, palette, cx),
        MariaDbTab::Config => mariadb_config_panel(&status, &config, ui, palette, running, cx),
        MariaDbTab::Users => mariadb_users_panel(&status, running, ui, palette, cx),
        MariaDbTab::Databases => mariadb_databases_panel(&status, running, ui, palette, cx),
    };

    let mut body = div()
        .id("mariadb-detail-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .gap_3()
        .overflow_y_scrollbar()
        .child(mariadb_status_bar(data, palette, runtime, cx))
        .child(tab_bar)
        .child(panel);

    if let Some(error) = &ui.error {
        body = body.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .child(error.clone()),
        );
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .p_6()
        .gap_4()
        .child(runtime_header(RuntimeTab::MariaDb))
        .child(body)
        .into_any_element()
}

fn section_card(title: &str, palette: Palette, content: impl IntoElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(div().text_sm().text_color(palette.muted).child(title.to_string()))
        .child(content)
        .into_any_element()
}

fn mariadb_connection_panel(
    status: &devhub_core::mariadb_runtime::MariaDbStatus,
    config: &devhub_core::mariadb_runtime::MariaDbConfig,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let password_display = if ui.show_password {
        config.root_password.clone()
    } else {
        "•".repeat(config.root_password.chars().count().max(8))
    };
    let host_for_cmd = if config.bind_address == "0.0.0.0" {
        "127.0.0.1".to_string()
    } else {
        config.bind_address.clone()
    };
    let cmd = format!(
        "mariadb -h {} -P {} -u root -p",
        host_for_cmd, config.port
    );
    let _ = status;
    section_card(
        "连接信息",
        palette,
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_6()
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(format!("主机 {}", config.bind_address)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(format!("端口 {}", config.port)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child("用户 root"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(56.0))
                            .text_xs()
                            .text_color(palette.muted)
                            .child("密码"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .font_family("Consolas")
                            .text_xs()
                            .text_color(palette.foreground)
                            .child(password_display),
                    )
                    .child(
                        Button::new("mariadb-password-toggle")
                            .compact()
                            .ghost()
                            .label(if ui.show_password { "隐藏" } else { "显示" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.toggle_mariadb_password(cx);
                            })),
                    )
                    .child(
                        Button::new("mariadb-password-copy")
                            .compact()
                            .ghost()
                            .label("复制")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.copy_mariadb_password(cx);
                            })),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(56.0))
                            .text_xs()
                            .text_color(palette.muted)
                            .child("命令行"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .font_family("Consolas")
                            .text_xs()
                            .text_color(palette.foreground)
                            .child(cmd.clone()),
                    )
                    .child(
                        Button::new("mariadb-copy-cmd")
                            .compact()
                            .ghost()
                            .label("复制")
                            .on_click({
                                let cmd = cmd.clone();
                                move |_, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(cmd.clone()));
                                }
                            }),
                    ),
            ),
    )
}

fn mariadb_config_panel(
    status: &devhub_core::mariadb_runtime::MariaDbStatus,
    config: &devhub_core::mariadb_runtime::MariaDbConfig,
    ui: &MariaDbUi,
    palette: Palette,
    running: bool,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let _ = status;
    let bind_local = if ui.bind_address == "127.0.0.1" {
        Button::new("mariadb-bind-local").compact().primary()
    } else {
        Button::new("mariadb-bind-local").compact().secondary()
    }
    .label("127.0.0.1")
    .on_click(cx.listener(|this, _, _, cx| {
        this.set_mariadb_bind_address("127.0.0.1", cx);
    }));
    let bind_any = if ui.bind_address == "0.0.0.0" {
        Button::new("mariadb-bind-any").compact().primary()
    } else {
        Button::new("mariadb-bind-any").compact().secondary()
    }
    .label("0.0.0.0")
    .on_click(cx.listener(|this, _, _, cx| {
        this.set_mariadb_bind_address("0.0.0.0", cx);
    }));

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(section_card(
            "端口与监听地址",
            palette,
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().w(px(80.0)).text_xs().text_color(palette.muted).child("端口"))
                        .child(
                            Input::new(&ui.port_input)
                                .id("mariadb-port-input")
                                .w(px(120.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .w(px(80.0))
                                .text_xs()
                                .text_color(palette.muted)
                                .child("监听地址"),
                        )
                        .child(bind_local)
                        .child(bind_any),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("mariadb-settings-apply")
                                .compact()
                                .secondary()
                                .label("应用")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.apply_mariadb_settings(cx);
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette.muted)
                                .child(format!(
                                    "当前 端口 {} · 监听 {}",
                                    config.port, config.bind_address
                                )),
                        ),
                ),
        ))
        .child(section_card(
            "修改 root 密码",
            palette,
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Input::new(&ui.new_password_input)
                                .id("mariadb-new-password-input")
                                .w(px(300.0)),
                        )
                        .child(
                            Button::new("mariadb-generate-password")
                                .compact()
                                .ghost()
                                .label("生成随机密码")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.generate_mariadb_password(window, cx);
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Button::new("mariadb-root-password-apply")
                                .compact()
                                .secondary()
                                .label("修改 root 密码")
                                .disabled(!running)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.submit_mariadb_root_password(cx);
                                })),
                        )
                        .child(div().text_xs().text_color(palette.muted).child(if running {
                            "输入新密码后点击按钮生效"
                        } else {
                            "启动 MariaDB 后可修改密码"
                        })),
                ),
        ))
        .into_any_element()
}

fn mariadb_users_panel(
    status: &devhub_core::mariadb_runtime::MariaDbStatus,
    running: bool,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let _ = status;
    let privilege_options = [
        "ALL PRIVILEGES",
        "SELECT, INSERT, UPDATE, DELETE",
        "SELECT",
    ];

    let mut user_rows = div().flex().flex_col().gap_1();
    if ui.users.is_empty() {
        user_rows = user_rows.child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(if running {
                    "暂无用户，点击「刷新」加载"
                } else {
                    "启动 MariaDB 后可查看用户"
                }),
        );
    } else {
        for user in &ui.users {
            user_rows = user_rows.child(
                div()
                    .text_xs()
                    .font_family("Consolas")
                    .text_color(palette.foreground)
                    .child(format!("{}@{}", user.user, user.host)),
            );
        }
    }

    let mut privilege_row = div().flex().flex_row().items_center().gap_1();
    for option in privilege_options {
        let selected = ui.privileges == option;
        let value = option.to_string();
        let id = format!("mariadb-priv-{}", option.replace(' ', "-"));
        let button = if selected {
            Button::new(id).compact().primary()
        } else {
            Button::new(id).compact().secondary()
        };
        privilege_row = privilege_row.child(button.label(option).on_click(cx.listener(
            move |this, _, _, cx| {
                this.set_mariadb_privileges(&value, cx);
            },
        )));
    }

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(section_card(
            "已有用户",
            palette,
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(user_rows)
                .child(
                    Button::new("mariadb-refresh-lists")
                        .compact()
                        .ghost()
                        .label("刷新")
                        .disabled(!running)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.refresh_mariadb_lists(cx);
                        })),
                ),
        ))
        .child(section_card(
            "新增用户",
            palette,
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            Input::new(&ui.user_name_input)
                                .id("mariadb-user-name")
                                .w(px(130.0)),
                        )
                        .child(
                            Input::new(&ui.user_host_input)
                                .id("mariadb-user-host")
                                .w(px(130.0)),
                        )
                        .child(
                            Input::new(&ui.user_password_input)
                                .id("mariadb-user-password")
                                .w(px(150.0)),
                        )
                        .child(
                            Input::new(&ui.user_database_input)
                                .id("mariadb-user-database")
                                .w(px(150.0)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().text_xs().text_color(palette.muted).child("权限"))
                        .child(privilege_row),
                )
                .child(
                    Button::new("mariadb-user-create")
                        .compact()
                        .secondary()
                        .label("新增用户")
                        .disabled(!running)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.create_mariadb_user(cx);
                        })),
                ),
        ))
        .into_any_element()
}

fn mariadb_databases_panel(
    status: &devhub_core::mariadb_runtime::MariaDbStatus,
    running: bool,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let _ = status;
    let mut db_rows = div().flex().flex_row().flex_wrap().gap_2();
    if ui.databases.is_empty() {
        db_rows = db_rows.child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(if running {
                    "暂无数据库，点击「刷新」加载"
                } else {
                    "启动 MariaDB 后可查看数据库"
                }),
        );
    } else {
        for name in &ui.databases {
            db_rows = db_rows.child(
                div()
                    .px_2()
                    .py_0p5()
                    .rounded_md()
                    .border_1()
                    .border_color(palette.border)
                    .text_xs()
                    .font_family("Consolas")
                    .child(name.clone()),
            );
        }
    }
    section_card(
        "数据库",
        palette,
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(db_rows)
            .child(
                Button::new("mariadb-refresh-databases")
                    .compact()
                    .ghost()
                    .label("刷新")
                    .disabled(!running)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh_mariadb_lists(cx);
                    })),
            ),
    )
}



fn mariadb_status_bar(
    data: &AppData,
    palette: Palette,
    runtime: &MariaDbRuntime,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let status = runtime.status(&data.install_root, &data.state);
    let has_version = status.version.is_some();
    let (state_text, state_color): (&str, Hsla) = if !has_version {
        ("未启用", palette.muted)
    } else {
        match status.state {
            MariaDbState::Stopped => ("已停止", palette.muted),
            MariaDbState::Initializing => ("初始化中", palette.info),
            MariaDbState::Starting => ("启动中", palette.info),
            MariaDbState::Running => ("运行中", palette.success),
            MariaDbState::Error => ("异常", palette.danger),
        }
    };
    let mut mariadb_entries = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == "mariadb")
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    mariadb_entries.sort_by(|left, right| version_cmp(&right.0, &left.0));
    let can_change_versions =
        !status.has_process && status.state != MariaDbState::Starting && status.state != MariaDbState::Initializing;

    let mariadb_label = if mariadb_entries.is_empty() {
        "未安装".to_string()
    } else {
        status
            .version
            .clone()
            .unwrap_or_else(|| "选择 MariaDB 版本".to_string())
    };
    let mariadb_entity = cx.entity().downgrade();
    let mariadb_menu_entries = mariadb_entries.clone();
    let selected_mariadb = status.version.clone();
    let mariadb_disabled = mariadb_entries.is_empty() || !can_change_versions;
    let mariadb_dropdown = Button::new("mariadb-global-version")
        .compact()
        .secondary()
        .label(mariadb_label)
        .dropdown_caret(true)
        .disabled(mariadb_disabled)
        .dropdown_menu(move |mut menu, _, _| {
            let entity = mariadb_entity.clone();
            for (version, variant) in &mariadb_menu_entries {
                let checked = selected_mariadb.as_deref() == Some(version.as_str());
                let version_value = version.clone();
                let variant_value = variant.clone();
                let entity = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(version.clone())
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity.update(cx, |this, cx| {
                                this.select_mariadb_version(&version_value, &variant_value, cx);
                            });
                        }),
                );
            }
            menu
        });

    let title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(div().text_sm().child("MariaDB"))
        .child(mariadb_dropdown)
        .child(div().text_xs().text_color(state_color).child(state_text));

    let mut info = div()
        .flex()
        .flex_col()
        .gap_1()
        .min_w(px(0.0))
        .child(title);

    if !has_version {
        let hint = if mariadb_entries.is_empty() {
            "请先在「环境 → MariaDB」安装一个 MariaDB 版本"
        } else {
            "请选择已安装的 MariaDB 版本（安装/删除请到「环境 → MariaDB」）"
        };
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(hint),
        );
    } else {
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.muted)
                .child(format!(
                    "端口 {} · 数据目录 {} · {}",
                    status.port,
                    status.data_dir.display(),
                    if status.initialized {
                        "已初始化（root 密码见 config/mariadb/root-password.txt）"
                    } else {
                        "首次启动时自动初始化并生成随机 root 密码"
                    }
                )),
        );
        if !status.port_available && matches!(status.state, MariaDbState::Stopped | MariaDbState::Error) {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.danger)
                    .child(format!("端口 {} 已被占用，启动前请先释放", status.port)),
            );
        }
        if let Some(error) = &status.last_error {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.danger)
                    .whitespace_normal()
                    .child(truncate_text(error, 220)),
            );
        }
    }

    let can_start = has_version
        && status.port_available
        && !status.has_process
        && status.state != MariaDbState::Starting
        && status.state != MariaDbState::Initializing;
    let can_restart = status.has_process
        && matches!(
            status.state,
            MariaDbState::Running | MariaDbState::Starting | MariaDbState::Initializing
        );
    let can_stop = status.has_process;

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
                            Button::new("mariadb-global-start")
                                .compact()
                                .secondary()
                                .label("启动")
                                .disabled(!can_start)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_mariadb(cx);
                                })),
                        )
                        .child(
                            Button::new("mariadb-global-restart")
                                .compact()
                                .secondary()
                                .label("重启")
                                .disabled(!can_restart)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.restart_mariadb(cx);
                                })),
                        )
                        .child(
                            Button::new("mariadb-global-stop")
                                .compact()
                                .secondary()
                                .label("停止")
                                .disabled(!can_stop)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.stop_mariadb(cx);
                                })),
                        ),
                ),
        )
        .into_any_element()
}

fn versions_block(
    tab: RuntimeTab,
    rows: &[(String, Option<&InstalledRuntime>)],
    active: Option<&RuntimeKey>,
    palette: Palette,
    installs: &[InstallProgress<'_>],
    pending_uninstall: Option<(&str, &str)>,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap_2()
        .child(div().text_sm().text_color(palette.muted).child("版本"))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .gap_2()
                .pr_2()
                .pb_2()
                .children(rows.iter().map(|(version, installed)| {
                    let entry = *installed;
                    let is_active = entry
                        .map(|entry| {
                            active
                                .map(|key| {
                                    key.version == entry.version && key.variant == entry.variant
                                })
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    let is_pending = entry
                        .map(|entry| {
                            pending_uninstall
                                .map(|(version, variant)| {
                                    version == entry.version.as_str()
                                        && variant == entry.variant.as_str()
                                })
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    let own_install = installs
                        .iter()
                        .find(|progress| progress.version == version.as_str())
                        .copied();
                    let is_installing = own_install.is_some();
                    let pending_any = pending_uninstall.is_some();
                    // Only an outstanding delete confirmation blocks the whole page.
                    // A download occupies just its own version row.
                    let busy = pending_any;
                    let variant = entry
                        .map(|entry| entry.variant.clone())
                        .unwrap_or_else(|| {
                            devhub_core::runtime_version_variant(tab.id(), version)
                                .ok()
                                .flatten()
                                .unwrap_or_else(|| default_variant(tab).to_string())
                        });

                    let can_install = entry.is_none() && !is_installing && !busy;
                    let can_activate = entry.is_some() && !is_active && !is_installing && !busy;
                    let can_deactivate = entry.is_some() && is_active && !is_installing && !busy;
                    let can_uninstall = entry.is_some() && !is_installing;

                    let progress = progress_cell(own_install, palette);

                    let actions: AnyElement = if is_pending {
                        let confirm_version = version.clone();
                        let confirm_variant = variant.clone();
                        let cancel_version = version.clone();
                        let cancel_variant = variant.clone();

                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(
                                Button::new(format!(
                                    "confirm-uninstall-{}-{}-{}",
                                    tab.id(),
                                    confirm_version,
                                    confirm_variant
                                ))
                                .compact()
                                .danger()
                                .label("确认删除")
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.confirm_uninstall(cx);
                                    },
                                )),
                            )
                            .child(
                                Button::new(format!(
                                    "cancel-uninstall-{}-{}-{}",
                                    tab.id(),
                                    cancel_version,
                                    cancel_variant
                                ))
                                .compact()
                                .ghost()
                                .label("取消")
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.cancel_uninstall(cx);
                                    },
                                )),
                            )
                            .into_any_element()
                    } else {
                        let install_version = version.clone();
                        let install_variant = variant.clone();
                        let install_tooltip = if entry.is_some() {
                            "已安装"
                        } else if is_installing {
                            "安装进行中"
                        } else if pending_any {
                            "请先确认或取消删除"
                        } else {
                            "安装"
                        };

                        let download =
                            Button::new(format!("install-{}-{}", tab.id(), install_version))
                                .compact()
                                .secondary()
                                .icon(IconName::Download)
                                .tooltip(install_tooltip)
                                .disabled(!can_install)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.start_install(&install_version, &install_variant, cx);
                                }));

                        let middle: AnyElement = if is_active {
                            let deactivate_version = version.clone();
                            let deactivate_variant = variant.clone();
                            let deactivate_tooltip = if is_installing {
                                "安装进行中"
                            } else if pending_any {
                                "请先确认或取消删除"
                            } else {
                                "已启用，点击停用"
                            };

                            Button::new(format!(
                                "deactivate-{}-{}-{}",
                                tab.id(),
                                deactivate_version,
                                deactivate_variant
                            ))
                            .compact()
                            .success()
                            .outline()
                            .icon(IconName::CircleCheck)
                            .tooltip(deactivate_tooltip)
                            .disabled(!can_deactivate)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.deactivate(&deactivate_version, &deactivate_variant, cx);
                            }))
                            .into_any_element()
                        } else if let Some(entry) = entry {
                            let activate_version = entry.version.clone();
                            let activate_variant = entry.variant.clone();
                            let activate_tooltip = if is_installing {
                                "安装进行中"
                            } else if pending_any {
                                "请先确认或取消删除"
                            } else {
                                "启用此版本"
                            };

                            Button::new(format!(
                                "activate-{}-{}-{}",
                                tab.id(),
                                activate_version,
                                activate_variant
                            ))
                            .compact()
                            .secondary()
                            .icon(IconName::Play)
                            .tooltip(activate_tooltip)
                            .disabled(!can_activate)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.activate(&activate_version, &activate_variant, cx);
                            }))
                            .into_any_element()
                        } else {
                            Button::new(format!("activate-{}-{}", tab.id(), version))
                                .compact()
                                .secondary()
                                .icon(IconName::Play)
                                .tooltip("尚未安装")
                                .disabled(true)
                                .into_any_element()
                        };

                        let uninstall_version = version.clone();
                        let uninstall_variant = variant.clone();
                        let uninstall_tooltip = if entry.is_none() {
                            "尚未安装"
                        } else if is_installing {
                            "安装进行中"
                        } else {
                            "删除"
                        };

                        let trash = Button::new(format!(
                            "uninstall-{}-{}-{}",
                            tab.id(),
                            uninstall_version,
                            uninstall_variant
                        ))
                        .compact()
                        .danger()
                        .icon(IconName::Trash)
                        .tooltip(uninstall_tooltip)
                        .disabled(!can_uninstall)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.request_uninstall(
                                &uninstall_version,
                                &uninstall_variant,
                                is_active,
                                cx,
                            );
                        }));

                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap_1()
                            .child(download)
                            .child(middle)
                            .child(trash)
                            .into_any_element()
                    };

                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .rounded_md()
                        .border_1()
                        .border_color(if is_pending || is_installing {
                            palette.accent
                        } else {
                            palette.border
                        })
                        .overflow_hidden()
                        .children(is_active.then(|| {
                            div().w(px(4.0)).flex_shrink_0().bg(palette.success)
                        }))
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .gap_3()
                                .p_3()
                                .child(
                                    div()
                                        .w(px(120.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(div().text_lg().child(version.clone()))
                                        .children((is_pending && is_active).then(|| {
                                            div()
                                                .text_sm()
                                                .text_color(palette.danger)
                                                .child("删除后会停用该运行时")
                                        })),
                                )
                                .child(progress)
                                .child(div().flex_1())
                                .child(
                                    div()
                                        .w(px(144.0))
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .justify_end()
                                        .child(actions),
                                ),
                        )
                }))
                .overflow_y_scrollbar()
                .id(format!("runtime-version-list-{}", tab.id())),
        )
}

fn phase_label(phase: &str) -> &'static str {
    if phase.contains("删除") {
        "删除中"
    } else if phase.contains("解压") || phase.contains("extracting") {
        "解压中"
    } else if phase.contains("校验")
        || phase.contains("verifying")
        || phase.contains("checksum")
        || phase.contains("cached")
    {
        "校验中"
    } else if phase.contains("下载")
        || phase.contains("download")
        || phase.contains("resum")
    {
        "下载中"
    } else if phase.contains("probe") || phase.contains("来源") {
        "选源中"
    } else {
        ""
    }
}

fn progress_cell(install: Option<InstallProgress<'_>>, palette: Palette) -> AnyElement {
    let Some(progress) = install else {
        return div().w(px(260.0)).flex_shrink_0().into_any_element();
    };

    let ratio = progress
        .total
        .map(|total| {
            if total == 0 {
                0.0
            } else {
                (progress.downloaded as f32 / total as f32).clamp(0.0, 1.0)
            }
        })
        .unwrap_or(0.0);
    let phase = phase_label(progress.phase);
    let label = if progress.paused {
        "已暂停".to_string()
    } else if phase == "下载中" && progress.total.is_some() {
        format!("{:.0}%", ratio * 100.0)
    } else if !phase.is_empty() {
        phase.to_string()
    } else if progress.total.is_some() {
        format!("{:.0}%", ratio * 100.0)
    } else {
        "…".to_string()
    };

    div()
        .w(px(260.0))
        .flex_shrink_0()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div().flex_1().child(
                Progress::new(format!("install-progress-{}", progress.version))
                    .value(ratio * 100.0)
                    .loading(progress.total.is_none() && !progress.paused)
                    .color(if progress.paused {
                        palette.muted
                    } else {
                        palette.info
                    })
                    .with_size(Size::Small),
            ),
        )
        .child(
            div()
                .w(px(72.0))
                .flex_shrink_0()
                .text_sm()
                .text_color(palette.muted)
                .child(label),
        )
        .into_any_element()
}

pub(crate) fn version_cmp(left: &str, right: &str) -> Ordering {
    let parse = |version: &str| {
        version
            .split(|c: char| c == '.' || c == '-' || c == 'u' || c == '_')
            .map(|part| {
                part.chars()
                    .take_while(|c| c.is_ascii_digit())
                    .collect::<String>()
                    .parse::<u64>()
                    .unwrap_or(0)
            })
            .collect::<Vec<_>>()
    };
    let left = parse(left);
    let right = parse(right);
    for (left, right) in left.iter().zip(&right) {
        match left.cmp(right) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    left.len().cmp(&right.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_cover_all_runtimes_in_order() {
        let grouped = [
            RuntimeCategory::Languages,
            RuntimeCategory::Databases,
            RuntimeCategory::Websites,
        ]
        .into_iter()
        .flat_map(|category| category.runtimes().iter().copied())
        .collect::<Vec<_>>();
        assert_eq!(grouped, RuntimeTab::ALL.to_vec());
        assert_eq!(RuntimeCategory::All.runtimes(), &RuntimeTab::ALL);
        assert_eq!(RuntimeCategory::All.first(), RuntimeTab::Python);
        assert_eq!(RuntimeCategory::Languages.first(), RuntimeTab::Python);
        assert_eq!(RuntimeCategory::Databases.first(), RuntimeTab::MySql);
        assert_eq!(RuntimeCategory::Websites.first(), RuntimeTab::Nginx);
    }

    #[test]
    fn orders_java_versions() {
        assert_eq!(version_cmp("27.0.1.1+4", "26.0.2.1+1"), Ordering::Greater);
        assert_eq!(version_cmp("26.0.2.1+1", "25.0.5.1+2"), Ordering::Greater);
        assert_eq!(version_cmp("25.0.5.1+2", "21.0.13.1+2"), Ordering::Greater);
        assert_eq!(version_cmp("21.0.13.1+2", "17.0.21.1+2"), Ordering::Greater);
        assert_eq!(version_cmp("11.0.33.1+1", "8u514-b01"), Ordering::Greater);
        assert_eq!(version_cmp("8u514-b01", "8u462-b01"), Ordering::Greater);
        assert_eq!(version_cmp("8u514-b01", "8u512-b09"), Ordering::Greater);
        assert_eq!(version_cmp("8u512-b09", "8u504-b01"), Ordering::Greater);
        assert_eq!(version_cmp("8u504-b01", "8u502-b07"), Ordering::Greater);
        assert_eq!(version_cmp("8u502-b07", "8u492-b09"), Ordering::Greater);
        assert_eq!(version_cmp("8u492-b09", "8u482-b08"), Ordering::Greater);
        assert_eq!(version_cmp("8.6.0", "8.5.13"), Ordering::Greater);
    }

    #[test]
    fn orders_python_versions() {
        assert_eq!(version_cmp("3.15.3", "3.14.11"), Ordering::Greater);
        assert_eq!(version_cmp("3.10.11", "3.9.13"), Ordering::Greater);
        assert_eq!(version_cmp("3.9.13", "3.5.4"), Ordering::Greater);
        assert_eq!(version_cmp("3.5.4", "2.7.18"), Ordering::Greater);
        assert_eq!(version_cmp("2.7.18", "2.7.17"), Ordering::Greater);
    }

    #[test]
    fn orders_go_and_node_versions() {
        assert_eq!(version_cmp("1.27.5", "1.26.12"), Ordering::Greater);
        assert_eq!(version_cmp("1.26.12", "1.25.14"), Ordering::Greater);
        assert_eq!(version_cmp("1.25.14", "1.25.9"), Ordering::Greater);
        assert_eq!(version_cmp("1.25.9", "1.24.13"), Ordering::Greater);
        assert_eq!(version_cmp("1.24.13", "1.20.14"), Ordering::Greater);
        assert_eq!(version_cmp("26.15.0", "24.24.0"), Ordering::Greater);
        assert_eq!(version_cmp("24.24.0", "22.24.0"), Ordering::Greater);
        assert_eq!(version_cmp("22.24.0", "20.20.2"), Ordering::Greater);
        assert_eq!(version_cmp("20.20.2", "18.20.8"), Ordering::Greater);
        assert_eq!(version_cmp("18.20.8", "16.20.2"), Ordering::Greater);
        assert_eq!(version_cmp("16.20.2", "14.21.3"), Ordering::Greater);
    }
}

pub fn not_initialized(message: &str, palette: Palette) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .h_full()
        .items_center()
        .justify_center()
        .p_6()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_3()
                .max_w(px(560.0))
                .child(div().text_xl().child("DevHub 尚未初始化"))
                .child(
                    div()
                        .text_sm()
                        .text_color(palette.muted)
                        .child(message.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .child("先在终端运行 devhub init，然后重新打开 DevHub"),
                ),
        )
}
