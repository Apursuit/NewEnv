use std::cmp::Ordering;

use newenv_core::{
    InstalledRuntime, RuntimeKey,
    mariadb_runtime::{MariaDbRuntime, MariaDbState},
    tomcat_runtime::{TomcatRuntime, TomcatState},
};
use gpui_kit::{
    AnyElement, Context, Hsla, InteractiveElement, IntoElement, ObjectFit, ParentElement,
    StatefulInteractiveElement, Styled, StyledImage,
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
    views::{
        modal_backdrop, modal_dialog,
        nginx_sites::{self, NginxSitesView, field_row, modal_titlebar},
    },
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
    Maven,
    Composer,
}

impl RuntimeTab {
    pub fn is_managed_db(self) -> bool {
        matches!(self, Self::MariaDb | Self::MySql | Self::Postgres)
    }

    pub const ALL: [RuntimeTab; 15] = [
        RuntimeTab::Python,
        RuntimeTab::Node,
        RuntimeTab::Java,
        RuntimeTab::Go,
        RuntimeTab::LlvmMingw,
        RuntimeTab::Php,
        RuntimeTab::Maven,
        RuntimeTab::Composer,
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
            RuntimeTab::Maven => "maven",
            RuntimeTab::Composer => "composer",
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
            RuntimeTab::Maven => "Maven",
            RuntimeTab::Composer => "Composer",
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
            RuntimeTab::Maven => "logos/maven.png",
            RuntimeTab::Composer => "logos/composer.png",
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
    Tools,
    Databases,
    Websites,
}

impl RuntimeCategory {
    pub const SECTIONS: [RuntimeCategory; 4] = [
        RuntimeCategory::Languages,
        RuntimeCategory::Tools,
        RuntimeCategory::Databases,
        RuntimeCategory::Websites,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RuntimeCategory::All => "环境",
            RuntimeCategory::Languages => "编程语言",
            RuntimeCategory::Tools => "开发工具",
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
            RuntimeCategory::Tools => &[RuntimeTab::Maven, RuntimeTab::Composer],
            RuntimeCategory::Databases => &[
                RuntimeTab::MySql,
                RuntimeTab::MariaDb,
                RuntimeTab::Postgres,
                RuntimeTab::Sqlite,
            ],
            RuntimeCategory::Websites => &[RuntimeTab::Nginx, RuntimeTab::Tomcat, RuntimeTab::Caddy],
        }
    }

    /// Runtimes listed on the standalone domain pages. SQLite is a CLI shell
    /// over an embedded library (no server, port, users or data dir), so the
    /// "数据库" page — which is about init/start/stop/databases/users —
    /// excludes it; it stays only inside the "环境" page's database group.
    pub fn page_runtimes(self) -> &'static [RuntimeTab] {
        match self {
            RuntimeCategory::Databases => {
                &[RuntimeTab::MySql, RuntimeTab::MariaDb, RuntimeTab::Postgres]
            }
            _ => self.runtimes(),
        }
    }

    pub fn first(self) -> RuntimeTab {
        self.runtimes()[0]
    }
}

pub fn default_variant(tab: RuntimeTab) -> &'static str {
    match tab {
        RuntimeTab::Php => "nts-x64",
        RuntimeTab::Python => "standalone-x64",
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
        RuntimeTab::Maven => "windows-x64",
        RuntimeTab::Composer => "phar",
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
    Config,
    Users,
    Databases,
}

impl MariaDbTab {
    pub const ALL: [MariaDbTab; 3] = [
        MariaDbTab::Databases,
        MariaDbTab::Users,
        MariaDbTab::Config,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MariaDbTab::Config => "配置",
            MariaDbTab::Users => "用户",
            MariaDbTab::Databases => "数据库",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            MariaDbTab::Config => "config",
            MariaDbTab::Users => "users",
            MariaDbTab::Databases => "databases",
        }
    }
}

/// A long-running MariaDB operation currently in flight (background thread).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MariaDbBusy {
    Restarting,
    ChangingPassword,
    CreatingUser,
    CreatingDatabase,
    DropDatabase,
    DropUser,
}

impl MariaDbBusy {
    pub fn label(self) -> &'static str {
        match self {
            MariaDbBusy::Restarting => "重启中",
            MariaDbBusy::ChangingPassword => "修改中",
            MariaDbBusy::CreatingUser => "创建中",
            MariaDbBusy::CreatingDatabase => "创建中",
            MariaDbBusy::DropDatabase => "删除中",
            MariaDbBusy::DropUser => "删除中",
        }
    }
}

/// Form state for the "新建用户 / 修改用户" modal.
pub struct MariaDbUserFormState {
    pub is_new: bool,
    /// Original identity when editing (used as the SQL target).
    pub edit_user: String,
    pub edit_host: String,
    pub user: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub host: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub password: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub error: Option<String>,
}

/// Form state for the "新建数据库" modal.
pub struct MariaDbDatabaseFormState {
    pub name: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    /// Selected user to bind (`user@host`), if any.
    pub bind_user: Option<(String, String)>,
    pub error: Option<String>,
}

/// Editable state for the MariaDB connection/config/users panel.
pub struct MariaDbUi {
    pub active_tab: MariaDbTab,
    pub busy: Option<MariaDbBusy>,
    /// Last observed "server is running" state, used to detect transitions.
    pub running: bool,
    pub port_input: gpui_kit::Entity<gpui_kit::component::input::InputState>,
    pub bind_address: String,
    pub users: Vec<newenv_core::mariadb_runtime::MariaDbUser>,
    pub databases: Vec<String>,
    pub owners: std::collections::BTreeMap<String, String>,
    pub pending_drop: Option<String>,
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
    caddy_runtime: Option<&newenv_core::CaddyRuntime>,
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
    } else if tab.is_managed_db() && category == RuntimeCategory::Databases {
        if let (Some(runtime), Some(ui)) = (mariadb_runtime, mariadb_ui) {
            mariadb_database_detail(tab, data, palette, runtime, ui, cx)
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
                .page_runtimes()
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

fn tool_prerequisite_hint(
    tab: RuntimeTab,
    data: &AppData,
    palette: Palette,
) -> Option<AnyElement> {
    let (runtime_id, runtime_label, tool_label, minimum) = match tab {
        RuntimeTab::Maven => ("java", "Java", "Maven", "Java 8+"),
        RuntimeTab::Composer => ("php", "PHP", "Composer", "PHP"),
        _ => return None,
    };
    let has_active = data.state.active.get(runtime_id).is_some_and(|key| {
        data.state.installed.iter().any(|entry| {
            entry.runtime == runtime_id
                && entry.version == key.version
                && entry.variant == key.variant
        })
    });
    if has_active {
        return None;
    }
    let has_installed = data
        .state
        .installed
        .iter()
        .any(|entry| entry.runtime == runtime_id);
    let text = if has_installed {
        format!(
            "{tool_label} 需要启用 {minimum}：请先到左侧「编程语言 → {runtime_label}」启用一个版本，否则对应命令无法运行。"
        )
    } else {
        format!(
            "{tool_label} 需要 {minimum}：请先到左侧「编程语言 → {runtime_label}」安装并启用一个版本，再使用 {tool_label}。"
        )
    };
    Some(
        div()
            .rounded_md()
            .border_1()
            .border_color(palette.warning)
            .bg(palette.warning.opacity(0.08))
            .p_3()
            .text_sm()
            .text_color(palette.warning)
            .child(text)
            .into_any_element(),
    )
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
        .children(tool_prerequisite_hint(tab, data, palette))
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
        if !tomcat_entries.is_empty() {
            info = info.child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child("请选择已安装的 Tomcat 版本（安装/删除请到「环境 → Tomcat」）"),
            );
        }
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
    engine: RuntimeTab,
    data: &AppData,
    palette: Palette,
    runtime: &MariaDbRuntime,
    ui: &MariaDbUi,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let status = runtime.status(&data.database_paths(engine), &data.state);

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

    let running = status.state == MariaDbState::Running;
    let panel = match ui.active_tab {
        MariaDbTab::Config => mariadb_config_panel(&data.database_paths(engine), &status, ui, palette, cx),
        MariaDbTab::Users => mariadb_users_panel(engine == RuntimeTab::Postgres, &status, running, ui, palette, cx),
        MariaDbTab::Databases => mariadb_databases_panel(engine == RuntimeTab::Postgres, &status, running, ui, palette, cx),
    };

    let scroll = div()
        .id("mariadb-detail-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .gap_3()
        .child(panel)
        .overflow_y_scrollbar();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h_0()
        .h_full()
        .p_6()
        .gap_4()
        .child(runtime_header(engine))
        .child(mariadb_status_bar(engine, data, palette, runtime, ui, cx))
        .child(tab_bar)
        .child(scroll)
        .into_any_element()
}


fn mariadb_config_panel(
    paths: &newenv_core::mariadb_runtime::MariaDbPaths,
    status: &newenv_core::mariadb_runtime::MariaDbStatus,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    use newenv_core::mariadb_runtime as db;
    let postgres = paths.is_postgres();
    let busy = ui.busy.is_some() || (postgres && (status.version.is_none() ||
        matches!(status.state, MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Stopping)));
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

    let panel = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .w(px(48.0))
                        .text_xs()
                        .text_color(palette.muted)
                        .child("端口"),
                )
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
                        .w(px(48.0))
                        .text_xs()
                        .text_color(palette.muted)
                        .child("监听"),
                )
                .child(bind_local)
                .child(bind_any)
                .child(
                    Button::new("mariadb-settings-apply")
                        .compact()
                        .primary()
                        .label("应用")
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.apply_mariadb_settings(cx);
                        })),
                ),
        );
    let mut shortcuts = vec![("打开数据目录", status.data_dir.clone())];
    if postgres {
        shortcuts.push(("打开配置文件", status.config_path.clone()));
    } else {
        shortcuts.push(("打开配置目录", db::config_dir(paths)));
        shortcuts.push(("打开日志目录", db::log_dir(paths)));
    }
    let mut buttons = div().flex().flex_wrap().gap_2();
    for (index, (label, path)) in shortcuts.into_iter().enumerate() {
        buttons = buttons.child(
            Button::new(format!("database-path-{index}"))
                .compact()
                .secondary()
                .label(label)
                .disabled(status.version.is_none() || !path.exists())
                .on_click(cx.listener(move |this, _, _, cx| this.open_database_path(&path, cx))),
        );
    }
    panel.child(buttons).into_any_element()
}

fn mariadb_users_panel(
    postgres: bool,
    _status: &newenv_core::mariadb_runtime::MariaDbStatus,
    running: bool,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    // Collapse the several root@<host> accounts (localhost, 127.0.0.1,
    // ::1, machine hostname) into a single "root" row.
    let admin = if postgres { "postgres" } else { "root" };
    let root_password = ui
        .users
        .iter()
        .find(|user| user.user == admin)
        .map(|user| user.password.clone());
    let mut display_users: Vec<newenv_core::mariadb_runtime::MariaDbUser> = Vec::new();
    if let Some(password) = root_password {
        display_users.push(newenv_core::mariadb_runtime::MariaDbUser {
            user: admin.to_string(),
            host: String::new(),
            password,
        });
    }
    display_users.extend(ui.users.iter().filter(|user| user.user != admin).cloned());

    let mut root = div().flex().flex_col().gap_4();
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
                    .child(format!("用户 ({})", display_users.len())),
            )
            .child(
                Button::new("mariadb-user-new")
                    .compact()
                    .primary()
                    .label("+ 新建用户")
                    .disabled(!running || ui.busy.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_new_mariadb_user_form(window, cx);
                    })),
            ),
    );
    if display_users.is_empty() {
        root = root.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .py_8()
                .text_color(palette.muted)
                .child("没有用户"),
        );
    } else {
        let mut rows = div().flex().flex_col().gap_2();
        for user in &display_users {
            let is_root = user.user == admin;
            let edit_user = user.user.clone();
            let edit_host = user.host.clone();
            let del_user = user.user.clone();
            let del_host = user.host.clone();
            let password_text = if user.password.is_empty() {
                "—".to_string()
            } else {
                user.password.clone()
            };
            let display_name = if user.host.is_empty() {
                user.user.clone()
            } else {
                format!("{}@{}", user.user, user.host)
            };
            let copy_password = user.password.clone();
            rows = rows.child(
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
                            .child(div().text_sm().child(display_name))
                            .child(
                                div()
                                    .id(format!(
                                        "mariadb-user-password-{}-{}",
                                        user.user, user.host
                                    ))
                                    .font_family("Consolas")
                                    .text_xs()
                                    .text_color(palette.muted)
                                    .cursor_pointer()
                                    .child(format!("密码  {password_text}"))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if !copy_password.is_empty() {
                                            this.copy_text(copy_password.clone(), "密码", cx);
                                        }
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .flex_shrink_0()
                            .gap_2()
                            .child(
                                Button::new(format!(
                                    "mariadb-user-edit-{}-{}",
                                    user.user, user.host
                                ))
                                .compact()
                                .secondary()
                                .label("修改")
                                .disabled(!running || ui.busy.is_some())
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_edit_mariadb_user_form(
                                        &edit_user, &edit_host, window, cx,
                                    );
                                })),
                            )
                            .child(
                                Button::new(format!(
                                    "mariadb-user-del-{}-{}",
                                    user.user, user.host
                                ))
                                .compact()
                                .danger()
                                .label("删除")
                                .disabled(is_root || !running || ui.busy.is_some())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.delete_mariadb_user(&del_user, &del_host, cx);
                                })),
                            ),
                    ),
            );
        }
        root = root.child(rows);
    }
    root.into_any_element()
}

fn mariadb_databases_panel(
    postgres: bool,
    _status: &newenv_core::mariadb_runtime::MariaDbStatus,
    running: bool,
    ui: &MariaDbUi,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let mut root = div().flex().flex_col().gap_4();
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
                    .child(format!("数据库 ({})", ui.databases.len())),
            )
            .child(
                Button::new("mariadb-db-new")
                    .compact()
                    .primary()
                    .label("+ 新建数据库")
                    .disabled(!running || ui.busy.is_some())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.open_mariadb_db_form(window, cx);
                    })),
            ),
    );
    if ui.databases.is_empty() {
        root = root.child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .items_center()
                .justify_center()
                .py_8()
                .text_color(palette.muted)
                .child(if running { "暂无数据库，点击新建开始开发" } else { "启动后可查看数据库列表" }),
        );
    } else {
        let mut rows = div().flex().flex_col().gap_2();
        for (index, name) in ui.databases.iter().enumerate() {
            let system = if postgres { newenv_core::postgresql_runtime::system(name) }
                else { newenv_core::mariadb_runtime::is_system_database(name) };
            let owner = ui.owners.get(name).filter(|_| postgres);
            let confirming = ui.pending_drop.as_deref() == Some(name.as_str());
            let db_name = name.clone();
            rows = rows.child(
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
                            .flex_1()
                            .min_w(px(0.0))
                            .text_sm()
                            .font_family("Consolas")
                            .text_color(palette.foreground)
                            .child(format!("#{} {}", index + 1, name)),
                    )
                    .children(owner.map(|user| {
                        div().flex_1().min_w(px(0.0)).text_sm()
                            .text_color(palette.muted).child(user.clone())
                    }))
                    .children(confirming.then(|| {
                        Button::new(format!("database-cancel-drop-{index}"))
                            .compact()
                            .secondary()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_database_drop(cx)))
                    }))
                    .child(
                        Button::new(format!("mariadb-db-del-{index}"))
                            .compact()
                            .danger()
                            .label(if confirming { "确认" } else { "删除" })
                            .disabled(system || !running || ui.busy.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.drop_mariadb_database(&db_name, cx);
                            })),
                    ),
            );
        }
        root = root.child(rows);
    }
    root.into_any_element()
}

pub(crate) fn mariadb_user_form_modal(
    postgres: bool,
    form: &MariaDbUserFormState,
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let title = if form.is_new { "新建用户" } else { "修改密码" };
    let mut body = div().flex().flex_col().flex_1().gap_3().min_h_0();
    if form.is_new {
        body = body
            .child(field_row(
                "用户名",
                Input::new(&form.user).id("mariadb-user-form-user").w_full(),
                palette,
            ));
        if !postgres {
            body = body.child(field_row(
                "主机",
                Input::new(&form.host).id("mariadb-user-form-host").w_full(),
                palette,
            ));
        }
    } else {
        let edit_label = if form.edit_host.is_empty() {
            form.edit_user.clone()
        } else {
            format!("{}@{}", form.edit_user, form.edit_host)
        };
        body = body.child(field_row(
            "用户",
            div().text_sm().child(edit_label).into_any_element(),
            palette,
        ));
    }
    body = body.child(field_row(
        "密码",
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        Input::new(&form.password)
                            .id("mariadb-user-form-password")
                            .w_full(),
                    ),
            )
            .child(
                Button::new("mariadb-user-form-generate")
                    .compact()
                    .ghost()
                    .label("生成")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.generate_mariadb_user_form_password(window, cx);
                    })),
            )
            .into_any_element(),
        palette,
    ));

    let mut dialog = modal_dialog(palette, 520.0, modal_offset)
        .child(modal_titlebar(
            "mariadb-user-form",
            title.to_string(),
            palette,
            |this, cx| this.close_mariadb_user_form(cx),
            cx,
        ))
        .child(body);
    if let Some(error) = form.error.as_ref() {
        dialog = dialog.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.clone()),
        );
    }
    let dialog = dialog.child(
        div()
            .flex()
            .flex_row()
            .justify_end()
            .gap_2()
            .child(
                Button::new("mariadb-user-form-cancel")
                    .compact()
                    .secondary()
                    .label("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.close_mariadb_user_form(cx))),
            )
            .child(
                Button::new("mariadb-user-form-submit")
                    .compact()
                    .primary()
                    .label(if form.is_new { "创建" } else { "保存" })
                    .on_click(cx.listener(|this, _, _, cx| this.submit_mariadb_user_form(cx))),
            ),
    );
    modal_backdrop(palette, dialog).into_any_element()
}

pub(crate) fn mariadb_db_form_modal(
    postgres: bool,
    form: &MariaDbDatabaseFormState,
    users: &[newenv_core::mariadb_runtime::MariaDbUser],
    palette: Palette,
    modal_offset: (f32, f32),
    cx: &mut Context<AppView>,
) -> AnyElement {
    let default_owner = if postgres { "postgres" } else { "不绑定" };
    let bind_label = form
        .bind_user
        .as_ref()
        .map(|(user, host)| if postgres { user.clone() } else { format!("{user}@{host}") })
        .unwrap_or_else(|| default_owner.to_string());
    let entity = cx.entity().downgrade();
    let menu_users: Vec<(String, String)> = users
        .iter()
        .filter(|user| if postgres { user.user != "postgres" } else { user.user != "root" && user.user != "mariadb.sys" })
        .map(|user| (user.user.clone(), user.host.clone()))
        .collect();
    let selected = form.bind_user.clone();
    let dropdown = Button::new("mariadb-db-form-bind")
        .compact()
        .secondary()
        .label(bind_label)
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _, _| {
            let entity_none = entity.clone();
            menu = menu.item(
                PopupMenuItem::new(default_owner)
                    .checked(selected.is_none())
                    .on_click(move |_, _, cx| {
                        let _ = entity_none.update(cx, |this, cx| {
                            this.set_mariadb_db_form_bind_user(None, cx);
                        });
                    }),
            );
            for (user, host) in &menu_users {
                let checked = selected
                    .as_ref()
                    .map(|(u, h)| u == user && h == host)
                    .unwrap_or(false);
                let user_value = user.clone();
                let host_value = host.clone();
                let entity_click = entity.clone();
                menu = menu.item(
                    PopupMenuItem::new(if postgres { user.clone() } else { format!("{user}@{host}") })
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let _ = entity_click.update(cx, |this, cx| {
                                this.set_mariadb_db_form_bind_user(
                                    Some((user_value.clone(), host_value.clone())),
                                    cx,
                                );
                            });
                        }),
                );
            }
            menu
        });

    let dialog = modal_dialog(palette, 520.0, modal_offset)
        .child(modal_titlebar(
            "mariadb-db-form",
            "新建数据库".to_string(),
            palette,
            |this, cx| this.close_mariadb_db_form(cx),
            cx,
        ))
        .child(field_row(
            "数据库名",
            Input::new(&form.name).id("mariadb-db-form-name").w_full(),
            palette,
        ))
        .child(field_row(if postgres { "所有者" } else { "绑定用户" }, dropdown.into_any_element(), palette));
    let dialog = if let Some(error) = form.error.as_ref() {
        dialog.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(error.clone()),
        )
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
                Button::new("mariadb-db-form-cancel")
                    .compact()
                    .secondary()
                    .label("取消")
                    .on_click(cx.listener(|this, _, _, cx| this.close_mariadb_db_form(cx))),
            )
            .child(
                Button::new("mariadb-db-form-submit")
                    .compact()
                    .primary()
                    .label("创建")
                    .on_click(cx.listener(|this, _, _, cx| this.submit_mariadb_db_form(cx))),
            ),
    );
    modal_backdrop(palette, dialog).into_any_element()
}

fn database_version_label(
    has_entries: bool,
    has_version: bool,
    status_version: Option<&str>,
) -> String {
    if !has_entries {
        "未安装".to_string()
    } else if !has_version {
        "选择版本".to_string()
    } else {
        status_version
            .map(str::to_string)
            .unwrap_or_else(|| "选择版本".to_string())
    }
}

fn mariadb_status_bar(
    engine: RuntimeTab,
    data: &AppData,
    palette: Palette,
    runtime: &MariaDbRuntime,
    ui: &MariaDbUi,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let busy_kind = ui.busy;
    let status = runtime.status(&data.database_paths(engine), &data.state);
    let has_version = status.version.as_ref().is_some_and(|v| engine != RuntimeTab::MySql || newenv_core::mysql_runtime::supported(v));
    let base_text = || match status.state {
        MariaDbState::Stopped => ("已停止", palette.muted),
        MariaDbState::Initializing => ("初始化中", palette.info),
        MariaDbState::Starting => ("启动中", palette.info),
        MariaDbState::Stopping => ("停止中", palette.info),
        MariaDbState::Running => ("运行中", palette.success),
        MariaDbState::Error => ("异常", palette.danger),
    };
    let (state_text, state_color): (&str, Hsla) = if !has_version {
        ("未启用", palette.muted)
    } else if matches!(busy_kind, Some(MariaDbBusy::Restarting))
        && status.state != MariaDbState::Error
    {
        (busy_kind.map(MariaDbBusy::label).unwrap_or(""), palette.info)
    } else {
        base_text()
    };
    let mut mariadb_entries = data
        .state
        .installed
        .iter()
        .filter(|entry| entry.runtime == engine.id() && (engine != RuntimeTab::MySql || newenv_core::mysql_runtime::supported(&entry.version)))
        .map(|entry| (entry.version.clone(), entry.variant.clone()))
        .collect::<Vec<_>>();
    mariadb_entries.sort_by(|left, right| version_cmp(&right.0, &left.0));
    let busy = matches!(
        status.state,
        MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Stopping
    ) || status.has_process
        || busy_kind.is_some();

    let mariadb_label = database_version_label(
        !mariadb_entries.is_empty(),
        has_version,
        status.version.as_deref(),
    );
    let mariadb_entity = cx.entity().downgrade();
    let mariadb_menu_entries = mariadb_entries.clone();
    let selected_mariadb = status.version.clone();
    let mariadb_disabled = mariadb_entries.is_empty() || busy || status.has_process;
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
                .child(div().text_sm().child(engine.label()))
                .child(mariadb_dropdown)
                .child(div().text_sm().text_color(state_color).child(state_text)),
        );
    if let Some(error) = &status.last_error {
        info = info.child(
            div()
                .text_xs()
                .text_color(palette.danger)
                .whitespace_normal()
                .child(truncate_text(error, 220)),
        );
    }

    let can_start = has_version && !busy;
    let can_restart = has_version
        && status.has_process
        && status.state == MariaDbState::Running
        && busy_kind.is_none();
    let can_stop = has_version
        && status.has_process
        && status.state == MariaDbState::Running
        && busy_kind.is_none();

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
                            newenv_core::runtime_version_variant(tab.id(), version)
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
            RuntimeCategory::Tools,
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
        assert_eq!(RuntimeCategory::Tools.first(), RuntimeTab::Maven);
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
    fn database_version_label_matches_empty_and_active_states() {
        assert_eq!(database_version_label(false, false, None), "未安装");
        assert_eq!(database_version_label(false, false, Some("5.5.62")), "未安装");
        assert_eq!(database_version_label(true, false, None), "选择版本");
        assert_eq!(
            database_version_label(true, false, Some("5.5.62")),
            "选择版本"
        );
        assert_eq!(
            database_version_label(true, true, Some("8.4.13.1")),
            "8.4.13.1"
        );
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
                .child(div().text_xl().child("NewEnv 尚未初始化"))
                .child(
                    div()
                        .text_sm()
                        .text_color(palette.muted)
                        .child(message.to_string()),
                )
                .child(
                    div()
                        .text_sm()
                        .child("请确认安装目录可写且未被占用，然后重新打开 NewEnv"),
                ),
        )
}
