use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::Ordering,
    time::{Duration, Instant},
};

use newenv_core::{
    NewEnvError, SitePhpConfig, config::Config, format_bytes,
    mariadb_runtime::{MariaDbPaths, MariaDbRuntime, MariaDbState},
    php_site,
    site_runtime::{self, ProcessState, SiteRuntime},
    sites::{self, Site, SiteListen, SitePhp},
    state::State,
    tomcat_runtime::{self, TomcatRuntime, TomcatState},
};
use gpui_kit::{
    AnyElement, App, AppContext, ClipboardItem, Context, DispatchPhase, Entity, FocusHandle,
    Hsla, InteractiveElement, IntoElement, KeyDownEvent, MouseButton, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement, PathPromptOptions, Render, SharedString, StatefulInteractiveElement,
    Styled, StyledImage, Subscription, Task, Window,
    assets::IconName,
    component::{
        ActiveTheme, ElementExt, Icon, IndexPath, Theme, ThemeMode, TitleBar,
        button::{Button, ButtonVariants},
        input::{InputEvent, InputState},
        select::{SearchableVec, SelectState},
    },
    div, img, px, rgb,
};

use crate::{
    install_task::{self, InstallEvent, UninstallEvent, new_cancel_flag},
    metrics::{SystemMetrics, SystemSampler},
    views::{
        self, Palette,
        nginx_sites::{
            DeleteSiteState, NginxSitesView, SiteErrorState, SiteFormState, SiteFormTab,
            VersionSelect,
        },
        runtimes::{MariaDbBusy, RuntimeCategory, RuntimeTab, version_cmp},
    },
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Runtime,
    Database,
    Website,
    Downloads,
    Logs,
    Settings,
    About,
}

impl Page {
    fn category(self) -> Option<RuntimeCategory> {
        match self {
            Page::Runtime => Some(RuntimeCategory::All),
            Page::Database => Some(RuntimeCategory::Databases),
            Page::Website => Some(RuntimeCategory::Websites),
            _ => None,
        }
    }
}

pub struct AppData {
    pub install_root: std::path::PathBuf,
    pub bootstrap_path: std::path::PathBuf,
    pub bin_dir: std::path::PathBuf,
    pub state_path: std::path::PathBuf,
    pub cache_dir: std::path::PathBuf,
    pub logs_dir: std::path::PathBuf,
    pub path_contains_bin: bool,
    pub cache_bytes: u64,
    pub cache_enabled: bool,
    pub mirrors: newenv_core::MirrorSettings,
    pub libraries: Vec<newenv_core::LibraryStatus>,
    pub state: State,
    pub available: BTreeMap<&'static str, Vec<(String, String)>>,
    /// Resumable `.part` files found at startup, with their artifact metadata.
    pub downloads: newenv_core::DownloadSnapshot,
    pub sites: Vec<Site>,
    pub sites_error: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlobalNginxAction {
    Start,
    Restart,
    Stop,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GlobalTomcatAction {
    Start,
    Restart,
    Stop,
}

struct Message {
    error: bool,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JobStatus {
    Running,
    Paused,
    Finished,
    Failed,
}

pub struct InstallJob {
    pub id: u64,
    pub runtime: &'static str,
    pub version: String,
    pub variant: String,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub speed: u64,
    pub peak_speed: u64,
    pub phase: String,
    pub source: String,
    pub source_url: String,
    pub status: JobStatus,
    pub cancel: install_task::CancelFlag,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub duration_ms: u64,
    pub active_since: Option<Instant>,
}

fn accumulate_active_time(job: &mut InstallJob) {
    if let Some(since) = job.active_since.take() {
        job.duration_ms = job
            .duration_ms
            .saturating_add(since.elapsed().as_millis() as u64);
    }
}

fn finish_job_clock(job: &mut InstallJob) {
    accumulate_active_time(job);
    job.finished_at = Some(newenv_core::unix_now_seconds());
}

struct RemoveJob {
    version: String,
}

struct PendingUninstall {
    runtime: &'static str,
    version: String,
    variant: String,
    active: bool,
}

struct ExitConfirmState {
    services: Vec<&'static str>,
}

pub struct AppView {
    page: Page,
    tab: RuntimeTab,
    loading: bool,
    _startup_task: Option<Task<()>>,
    data: Result<AppData, String>,
    message: Option<Message>,
    message_seq: u64,
    message_task: Option<Task<()>>,
    jobs: BTreeMap<u64, InstallJob>,
    install_tasks: BTreeMap<u64, Task<()>>,
    next_job_id: u64,
    jobs_persisted_at: Instant,
    pending_clear_jobs: bool,
    pending_cache_clear: bool,
    removing: Option<RemoveJob>,
    #[allow(dead_code)]
    uninstall_task: Option<Task<()>>,
    pending_uninstall: Option<PendingUninstall>,
    logs: newenv_core::Logs,
    log_search: Entity<InputState>,
    _log_search_sub: Subscription,
    logs_newest_first: bool,
    metrics: SystemMetrics,
    metrics_sampler: SystemSampler,
    #[allow(dead_code)]
    metrics_task: Option<Task<()>>,
    site_form: Option<SiteFormState>,
    caddy_form: Option<views::caddy_sites::CaddyFormState>,
    caddy_delete: Option<views::caddy_sites::CaddyDeleteState>,
    site_error: Option<SiteErrorState>,
    pending_site_delete: Option<DeleteSiteState>,
    pending_exit: Option<ExitConfirmState>,
    site_modal_offset: (f32, f32),
    site_modal_drag_start: Option<(f32, f32, f32, f32)>,
    focus_handle: FocusHandle,
    modal_focus_active: bool,
    site_runtime: SiteRuntime,
    caddy_runtime: newenv_core::CaddyRuntime,
    tomcat_runtime: TomcatRuntime,
    mariadb_runtime: MariaDbRuntime,
    mysql_runtime: MariaDbRuntime,
    postgres_runtime: MariaDbRuntime,
    mariadb_ui: views::runtimes::MariaDbUi,
    mariadb_user_form: Option<views::runtimes::MariaDbUserFormState>,
    mariadb_db_form: Option<views::runtimes::MariaDbDatabaseFormState>,
    #[allow(dead_code)]
    mariadb_refresh_task: Option<Task<()>>,
    #[allow(dead_code)]
    mariadb_reset_task: Option<Task<()>>,
    #[allow(dead_code)]
    tomcat_poll_task: Option<Task<()>>,
    #[allow(dead_code)]
    mariadb_poll_task: Option<Task<()>>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let close_weak = cx.weak_entity();
        window.on_window_should_close(cx, move |_window, cx| {
            close_weak
                .update(cx, |this, cx| this.handle_close_requested(cx))
                .unwrap_or(true)
        });
        // First launch may create the install layout, copy newenv.exe and add
        // PATH entries. Keep that work off the UI thread so the window paints
        // immediately and stays responsive while initialization finishes.
        let (tx, rx) = async_channel::unbounded();
        std::thread::spawn(move || {
            let data = ensure_initialized().and_then(|()| load_data());
            let logs = match &data {
                Ok(data) => newenv_core::read_logs(&data.install_root, 300).unwrap_or_default(),
                Err(_) => newenv_core::Logs::default(),
            };
            let _ = tx.send_blocking((data, logs));
        });
        let startup_task = cx.spawn(async move |this, cx| {
            if let Ok((data, logs)) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    let (jobs, max_job_id) = match &data {
                        Ok(data) => load_jobs_from_history(&data.install_root),
                        Err(_) => (BTreeMap::new(), 0),
                    };
                    this.data = data;
                    this.logs = logs;
                    this.jobs = jobs;
                    this.next_job_id = max_job_id.saturating_add(1).max(1);
                    this.loading = false;
                    cx.notify();
                });
            }
        });
        let mut metrics_sampler = SystemSampler::new();
        let metrics = metrics_sampler.sample();
        let metrics_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let result = this.update(cx, |this, cx| {
                    this.metrics = this.metrics_sampler.sample();
                    if this.page == Page::Home {
                        cx.notify();
                    }
                });
                if result.is_err() {
                    break;
                }
            }
        });

        let tomcat_runtime = TomcatRuntime::new();
        let tomcat_dirty = tomcat_runtime.clone();
        let tomcat_poll_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                if tomcat_dirty.take_dirty() {
                    let result = this.update(cx, |this, cx| {
                        if this.page == Page::Website && this.tab == RuntimeTab::Tomcat {
                            cx.notify();
                        }
                    });
                    if result.is_err() {
                        break;
                    }
                }
            }
        });

        let mariadb_runtime = MariaDbRuntime::new();
        let mysql_runtime = MariaDbRuntime::new();
        let postgres_runtime = MariaDbRuntime::new();
        let postgres_dirty = postgres_runtime.clone();
        let mysql_dirty = mysql_runtime.clone();
        let mariadb_dirty = mariadb_runtime.clone();
        let mariadb_poll_task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                if mariadb_dirty.take_dirty() | mysql_dirty.take_dirty() | postgres_dirty.take_dirty() {
                    let result = this.update(cx, |this, cx| {
                        if let Ok(data) = &this.data {
                            let state = this
                                .database_runtime()
                                .status(&data.database_paths(this.tab), &data.state)
                                .state;
                            if this.mariadb_ui.busy == Some(MariaDbBusy::Restarting)
                                && matches!(state, MariaDbState::Running | MariaDbState::Error)
                            {
                                this.mariadb_ui.busy = None;
                            }
                            // Auto-refresh the users/databases lists when the
                            // server transitions to Running (initial start,
                            // restart, reset, or switching version).
                            let running = state == MariaDbState::Running;
                            if running != this.mariadb_ui.running {
                                this.mariadb_ui.running = running;
                                if running {
                                    if this.page == Page::Database
                                        && this.tab.is_managed_db()
                                    {
                                        this.refresh_mariadb_lists(cx);
                                    }
                                } else {
                                    this.mariadb_refresh_task = None;
                                    this.mariadb_ui.pending_drop = None;
                                    this.mariadb_ui.users.clear();
                                    this.mariadb_ui.databases.clear();
                                }
                            }
                        }
                        if this.page == Page::Database && this.tab.is_managed_db() {
                            cx.notify();
                        }
                    });
                    if result.is_err() {
                        break;
                    }
                }
            }
        });

        let log_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索日志关键字…".to_string()));
        let log_search_sub = cx.subscribe(&log_search, |_, _, _: &InputEvent, cx| {
            cx.notify();
        });
        let focus_handle = cx.focus_handle();
        let mariadb_ui = views::runtimes::MariaDbUi {
            active_tab: views::runtimes::MariaDbTab::Databases,
            pending_drop: None,
            busy: None,
            running: false,
            port_input: new_input(window, cx, "3306", ""),
            bind_address: "127.0.0.1".to_string(),
            users: Vec::new(),
            databases: Vec::new(),
            owners: Default::default(),
        };

        Self {
            page: Page::Home,
            tab: RuntimeTab::Python,
            loading: true,
            _startup_task: Some(startup_task),
            data: Err(String::new()),
            message: None,
            message_seq: 0,
            message_task: None,
            jobs: BTreeMap::new(),
            install_tasks: BTreeMap::new(),
            next_job_id: 1,
            jobs_persisted_at: Instant::now(),
            pending_clear_jobs: false,
            pending_cache_clear: false,
            removing: None,
            uninstall_task: None,
            pending_uninstall: None,
            logs: newenv_core::Logs::default(),
            log_search,
            _log_search_sub: log_search_sub,
            logs_newest_first: true,
            metrics,
            metrics_sampler,
            metrics_task: Some(metrics_task),
            site_form: None,
            caddy_form: None,
            caddy_delete: None,
            site_error: None,
            pending_site_delete: None,
            pending_exit: None,
            site_modal_offset: (0.0, 0.0),
            site_modal_drag_start: None,
            focus_handle,
            modal_focus_active: false,
            site_runtime: SiteRuntime::new(),
            caddy_runtime: newenv_core::CaddyRuntime::new(),
            tomcat_runtime,
            mariadb_runtime,
            mysql_runtime,
            postgres_runtime,
            mariadb_ui,
            mariadb_user_form: None,
            mariadb_db_form: None,
            mariadb_refresh_task: None,
            mariadb_reset_task: None,
            tomcat_poll_task: Some(tomcat_poll_task),
            mariadb_poll_task: Some(mariadb_poll_task),
        }
    }

    fn database_runtime(&self) -> &MariaDbRuntime {
        self.database_runtime_for(self.tab)
    }

    fn database_runtime_for(&self, tab: RuntimeTab) -> &MariaDbRuntime {
        match tab {
            RuntimeTab::Postgres => &self.postgres_runtime,
            RuntimeTab::MySql => &self.mysql_runtime,
            _ => &self.mariadb_runtime,
        }
    }

    pub fn select_runtime(&mut self, tab: RuntimeTab, cx: &mut Context<Self>) {
        if tab.is_managed_db() && self.page == Page::Database {
            self.reset_mariadb_view();
        }
        self.tab = tab;
        self.message = None;
        self.pending_uninstall = None;
        if tab.is_managed_db() && self.page == Page::Database {
            if let Ok(data) = &self.data {
                let running = self
                    .database_runtime()
                    .status(&data.database_paths(self.tab), &data.state)
                    .state
                    == MariaDbState::Running;
                self.mariadb_ui.running = running;
                if running {
                    self.refresh_mariadb_lists(cx);
                }
            }
        }
        cx.notify();
    }

    fn persist_jobs(&mut self, force: bool) {
        if !force && self.jobs_persisted_at.elapsed() < Duration::from_secs(1) {
            return;
        }
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        self.jobs_persisted_at = Instant::now();
        let records = self
            .jobs
            .values()
            .map(|job| newenv_core::DownloadHistoryJob {
                id: job.id,
                runtime: job.runtime.to_string(),
                version: job.version.clone(),
                variant: job.variant.clone(),
                downloaded: job.downloaded,
                total: job.total,
                peak_speed: job.peak_speed,
                phase: job.phase.clone(),
                source: job.source.clone(),
                source_url: job.source_url.clone(),
                status: match job.status {
                    JobStatus::Running => "running",
                    JobStatus::Paused => "paused",
                    JobStatus::Finished => "finished",
                    JobStatus::Failed => "failed",
                }
                .to_string(),
                started_at: job.started_at,
                finished_at: job.finished_at,
                duration_ms: job.duration_ms.saturating_add(
                    job.active_since
                        .map(|since| since.elapsed().as_millis() as u64)
                        .unwrap_or(0),
                ),
            })
            .collect();
        if let Err(err) = newenv_core::write_history(&install_root, records) {
            self.log_error(&format!("保存下载记录失败：{err}"));
        }
    }

    fn running_services(&self) -> Vec<&'static str> {
        let Ok(data) = &self.data else {
            return Vec::new();
        };
        let mut services = Vec::new();
        if self
            .site_runtime
            .nginx_status_global(&data.install_root, &data.state)
            .state
            == ProcessState::Running
        {
            services.push("Nginx");
        }
        let tomcat = self.tomcat_runtime.status(&data.state);
        if tomcat.has_process
            || matches!(tomcat.state, TomcatState::Starting | TomcatState::Running)
        {
            services.push("Tomcat");
        }
        if self.caddy_runtime.status(&data.install_root).state
            == newenv_core::CaddyProcessState::Running
        {
            services.push("Caddy");
        }
        let mariadb = self
            .mariadb_runtime
            .status(&data.database_paths(RuntimeTab::MariaDb), &data.state);
        if mariadb.has_process
            || matches!(
                mariadb.state,
                MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Running
            )
        {
            services.push("MariaDB");
        }
        let pg = self.postgres_runtime.status(&data.database_paths(RuntimeTab::Postgres), &data.state);
        if pg.has_process || matches!(pg.state, MariaDbState::Initializing | MariaDbState::Starting | MariaDbState::Stopping) {
            services.push("PostgreSQL");
        }
        if self.mysql_runtime.has_active_process() {
            services.push("MySQL");
        }
        services
    }

    fn handle_close_requested(&mut self, cx: &mut Context<Self>) -> bool {
        if self.pending_exit.is_some() {
            return false;
        }
        let services = self.running_services();
        if services.is_empty() {
            return true;
        }
        self.pending_exit = Some(ExitConfirmState { services });
        self.message = None;
        cx.notify();
        false
    }

    pub fn cancel_exit(&mut self, cx: &mut Context<Self>) {
        self.pending_exit = None;
        cx.notify();
    }

    pub fn confirm_exit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_exit.take() else {
            return;
        };
        if let Ok(data) = &self.data {
            let install_root = data.install_root.clone();
            let state = data.state.clone();
            if pending.services.contains(&"PostgreSQL") {
                let paths = MariaDbPaths::postgres(&install_root, &state);
                if let Err(err) = newenv_core::postgresql_runtime::stop_for_exit(&self.postgres_runtime, &paths, &state) {
                    self.set_message(true, err, cx);
                    return;
                }
            }
            if pending.services.contains(&"Nginx") {
                let running = self
                    .site_runtime
                    .nginx_status_global(&install_root, &state)
                    .state
                    == ProcessState::Running;
                if running {
                    match site_runtime::stop_global_nginx(&self.site_runtime, &install_root, &state)
                    {
                        Ok(_) => self.log_info("退出前已停止 Nginx"),
                        Err(err) => self.log_error(&format!("退出前停止 Nginx 失败：{err}")),
                    }
                }
                self.site_runtime.stop_all_php();
            }
            if pending.services.contains(&"Tomcat") {
                let status = self.tomcat_runtime.status(&state);
                if status.has_process
                    || matches!(status.state, TomcatState::Starting | TomcatState::Running)
                {
                    match self.tomcat_runtime.stop(&state) {
                        Ok(()) => self.log_info("退出前已停止 Tomcat"),
                        Err(err) => self.log_error(&format!("退出前停止 Tomcat 失败：{err}")),
                    }
                }
            }
            if pending.services.contains(&"Caddy") {
                let running = self.caddy_runtime.status(&install_root).state
                    == newenv_core::CaddyProcessState::Running;
                if running {
                    match self.caddy_runtime.stop(&install_root, &state) {
                        Ok(()) => self.log_info("退出前已停止 Caddy"),
                        Err(err) => self.log_error(&format!("退出前停止 Caddy 失败：{err}")),
                    }
                }
            }
            for mysql in [true, false] {
                let name = if mysql { "MySQL" } else { "MariaDB" };
                if pending.services.contains(&name) {
                    let paths = MariaDbPaths::for_engine(&install_root, &state, mysql);
                    let runtime = if mysql { &self.mysql_runtime } else { &self.mariadb_runtime };
                    if let Err(err) = runtime.stop_for_exit(&paths, &state) {
                        self.set_message(true, err, cx);
                        return;
                    }
                }
            }
            // Clean up any php-cgi processes owned by Caddy (whether Caddy was
            // just stopped or the user closed the app with Caddy not running).
            newenv_core::caddy_cli_stop_php(&install_root);
        }
        self.pending_exit = None;
        window.remove_window();
        cx.notify();
    }

    fn handle_modal_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.is_held {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }
        let key = event.keystroke.key.as_str();
        let is_escape = key == "escape";
        let is_enter = key == "enter" && !modifiers.shift;
        if !is_escape && !is_enter {
            return;
        }

        if self.pending_exit.is_some() {
            if is_escape {
                self.cancel_exit(cx);
            } else {
                self.confirm_exit(window, cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.mariadb_user_form.is_some() {
            if is_escape {
                self.close_mariadb_user_form(cx);
            } else {
                self.submit_mariadb_user_form(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.mariadb_db_form.is_some() {
            if is_escape {
                self.close_mariadb_db_form(cx);
            } else {
                self.submit_mariadb_db_form(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.site_error.is_some() {
            if is_escape || is_enter {
                self.close_site_error(cx);
                cx.stop_propagation();
            }
            return;
        }
        if self.pending_site_delete.is_some() {
            if is_escape {
                self.cancel_delete_site(cx);
            } else {
                self.confirm_delete_site(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.site_form.is_some() {
            if is_escape {
                self.close_site_form(cx);
            } else {
                self.submit_site_form(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.caddy_delete.is_some() {
            if is_escape {
                self.cancel_delete_caddy(cx);
            } else {
                self.confirm_delete_caddy(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.caddy_form.is_some() {
            if is_escape {
                self.close_caddy_form(cx);
            } else {
                self.submit_caddy_form(cx);
            }
            cx.stop_propagation();
            return;
        }
        if self.pending_cache_clear {
            if is_escape {
                self.cancel_clear_cache(cx);
            } else {
                self.confirm_clear_cache(cx);
            }
            cx.stop_propagation();
        }
    }

    pub fn copy_text(&mut self, text: String, label: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.set_message(false, format!("已复制{label}"), cx);
    }

    pub fn open_environment(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Runtime;
        self.tab = RuntimeCategory::All.first();
        self.message = None;
        self.pending_uninstall = None;
        cx.notify();
    }

    pub fn open_website(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Website;
        self.tab = RuntimeCategory::Websites.first();
        self.message = None;
        self.pending_uninstall = None;
        cx.notify();
    }

    pub fn open_database(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Database;
        self.select_runtime(RuntimeCategory::Databases.first(), cx);
        self.message = None;
        self.pending_uninstall = None;
        cx.notify();
    }

    pub fn open_downloads(&mut self, cx: &mut Context<Self>) {
        self.page = Page::Downloads;
        self.message = None;
        self.pending_uninstall = None;
        cx.notify();
    }

    pub fn toggle_logs_order(&mut self, cx: &mut Context<Self>) {
        self.logs_newest_first = !self.logs_newest_first;
        cx.notify();
    }

    fn reset_site_modal_position(&mut self) {
        self.site_modal_offset = (0.0, 0.0);
        self.site_modal_drag_start = None;
    }

    pub fn begin_site_modal_drag(&mut self, x: f32, y: f32) {
        let (base_x, base_y) = self.site_modal_offset;
        self.site_modal_drag_start = Some((x, y, base_x, base_y));
    }

    pub fn update_site_modal_drag(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        if let Some((start_x, start_y, base_x, base_y)) = self.site_modal_drag_start {
            self.site_modal_offset = (base_x + x - start_x, base_y + y - start_y);
            cx.notify();
        }
    }

    pub fn open_new_site_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (install_root, has_active_nginx, php_versions, php_default, php_config) =
            match &self.data {
                Ok(data) => {
                    let php_versions = installed_versions(&data.state, "php");
                    let php_default = default_version(&data.state, "php", &php_versions);
                    let php_config = resolve_site_php_form_config(
                        None,
                        &data.state,
                        php_default.as_deref(),
                        None,
                    );
                    (
                        data.install_root.clone(),
                        sites::active_nginx_version(&data.state).is_some(),
                        php_versions.clone(),
                        php_default,
                        php_config,
                    )
                }
                Err(_) => return,
            };
        if !has_active_nginx {
            self.set_message(
                true,
                "请先在「环境 → Nginx」启用一个已安装的 Nginx 版本后再创建站点".into(),
                cx,
            );
            return;
        }
        let store = match sites::load_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.set_message(true, err, cx);
                return;
            }
        };
        let site_id = sites::generate_site_id(&store);
        let name = new_input(window, cx, "", "");
        let port = new_input(window, cx, "80", "");
        let domains = new_input(window, cx, "", "demo.test（可选，逗号或空格分隔）");
        let root = new_input(window, cx, "", "");
        let php_select = new_version_select(window, cx, &php_versions, php_default.as_deref());
        let php_memory_limit = new_input(
            window,
            cx,
            php_config.memory_limit.as_deref().unwrap_or(""),
            "",
        );
        let php_upload_max_filesize = new_input(
            window,
            cx,
            php_config.upload_max_filesize.as_deref().unwrap_or(""),
            "",
        );
        let php_post_max_size = new_input(
            window,
            cx,
            php_config.post_max_size.as_deref().unwrap_or(""),
            "",
        );
        let php_max_execution_time = new_input(
            window,
            cx,
            &php_config
                .max_execution_time
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "",
        );
        let php_max_input_vars = new_input(
            window,
            cx,
            &php_config
                .max_input_vars
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "",
        );
        let php_date_timezone = new_input(
            window,
            cx,
            php_config.date_timezone.as_deref().unwrap_or(""),
            "例如 Asia/Shanghai",
        );
        self.site_form = Some(SiteFormState {
            is_new: true,
            site_id,
            active_tab: SiteFormTab::Basic,
            name,
            enabled: false,
            listen_address: "127.0.0.1".into(),
            port,
            domains,
            root,
            index_php: false,
            index_html: true,
            php_enabled: false,
            php_select,
            php_versions,
            fastcgi_port: None,
            php_memory_limit,
            php_upload_max_filesize,
            php_post_max_size,
            php_max_execution_time,
            php_max_input_vars,
            php_display_errors: php_config.display_errors.unwrap_or(true),
            php_date_timezone,
            php_extensions: php_config.extensions,
            error: None,
        });
        self.site_error = None;
        self.pending_site_delete = None;
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn open_edit_site_form(
        &mut self,
        site_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (state, site) = match &self.data {
            Ok(data) => {
                let site = data.sites.iter().find(|site| site.id == site_id).cloned();
                (data.state.clone(), site)
            }
            Err(_) => return,
        };
        let Some(site) = site else {
            self.set_message(true, "站点不存在".into(), cx);
            return;
        };
        let php_versions = installed_versions(&state, "php");
        let php_default = default_version(&state, "php", &php_versions);
        let php_config = resolve_site_php_form_config(
            Some(&site.php.config),
            &state,
            site.php.version.as_deref(),
            php_default.as_deref(),
        );
        let name = new_input(window, cx, &site.name, "");
        let port = new_input(window, cx, &site.listen.port.to_string(), "");
        let domains_text = site.domains.join(", ");
        let domains = new_input(
            window,
            cx,
            &domains_text,
            "demo.test（可选，逗号或空格分隔）",
        );
        let root = new_input(window, cx, &site.root, "");
        let php_select = new_version_select(
            window,
            cx,
            &php_versions,
            site.php.version.as_deref(),
        );
        let php_memory_limit = new_input(
            window,
            cx,
            php_config.memory_limit.as_deref().unwrap_or(""),
            "",
        );
        let php_upload_max_filesize = new_input(
            window,
            cx,
            php_config.upload_max_filesize.as_deref().unwrap_or(""),
            "",
        );
        let php_post_max_size = new_input(
            window,
            cx,
            php_config.post_max_size.as_deref().unwrap_or(""),
            "",
        );
        let php_max_execution_time = new_input(
            window,
            cx,
            &php_config
                .max_execution_time
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "",
        );
        let php_max_input_vars = new_input(
            window,
            cx,
            &php_config
                .max_input_vars
                .map(|value| value.to_string())
                .unwrap_or_default(),
            "",
        );
        let php_date_timezone = new_input(
            window,
            cx,
            php_config.date_timezone.as_deref().unwrap_or(""),
            "例如 Asia/Shanghai",
        );
        self.site_form = Some(SiteFormState {
            is_new: false,
            site_id: site.id.clone(),
            active_tab: SiteFormTab::Basic,
            name,
            enabled: site.enabled,
            listen_address: site.listen.address.clone(),
            port,
            domains,
            root,
            index_php: site.index.iter().any(|entry| entry == "index.php"),
            index_html: site.index.iter().any(|entry| entry == "index.html"),
            php_enabled: site.php.enabled,
            php_select,
            php_versions,
            fastcgi_port: site.php.fastcgi_port,
            php_memory_limit,
            php_upload_max_filesize,
            php_post_max_size,
            php_max_execution_time,
            php_max_input_vars,
            php_display_errors: php_config.display_errors.unwrap_or(true),
            php_date_timezone,
            php_extensions: php_config.extensions,
            error: None,
        });
        self.site_error = None;
        self.pending_site_delete = None;
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn close_site_form(&mut self, cx: &mut Context<Self>) {
        self.site_form = None;
        cx.notify();
    }

    pub fn set_site_form_address(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(form) = self.site_form.as_mut() {
            form.listen_address = address.to_string();
        }
        cx.notify();
    }

    pub fn set_site_form_tab(&mut self, tab: SiteFormTab, cx: &mut Context<Self>) {
        if let Some(form) = self.site_form.as_mut() {
            form.active_tab = tab;
        }
        cx.notify();
    }

    pub fn toggle_site_form_php_extension(
        &mut self,
        extension: &str,
        checked: bool,
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = self.site_form.as_mut() {
            if !form.php_enabled {
                return;
            }
            if checked {
                if !form.php_extensions.iter().any(|item| item == extension) {
                    form.php_extensions.push(extension.to_string());
                }
            } else {
                form.php_extensions.retain(|item| item != extension);
            }
            form.php_extensions = php_site::normalize_extensions(&form.php_extensions);
        }
        cx.notify();
    }

    pub fn set_site_form_display_errors(&mut self, checked: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.site_form.as_mut() {
            if form.php_enabled {
                form.php_display_errors = checked;
            }
        }
        cx.notify();
    }

    pub fn reset_site_php_config_defaults(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = self.site_form.as_ref() else {
            return;
        };
        if !form.php_enabled {
            return;
        }
        let version = form
            .php_select
            .read(cx)
            .selected_value()
            .map(|value| value.to_string());
        let root = match &self.data {
            Ok(data) => version
                .as_deref()
                .and_then(|version| sites::installed_runtime_root(&data.state, "php", version)),
            Err(_) => None,
        };
        let defaults = php_site::default_php_config(root.as_deref());
        let memory_limit = form.php_memory_limit.clone();
        let upload_max_filesize = form.php_upload_max_filesize.clone();
        let post_max_size = form.php_post_max_size.clone();
        let max_execution_time = form.php_max_execution_time.clone();
        let max_input_vars = form.php_max_input_vars.clone();
        let date_timezone = form.php_date_timezone.clone();
        memory_limit.update(cx, |state, cx| {
            state.set_value(
                defaults.memory_limit.clone().unwrap_or_default(),
                window,
                cx,
            );
        });
        upload_max_filesize.update(cx, |state, cx| {
            state.set_value(
                defaults.upload_max_filesize.clone().unwrap_or_default(),
                window,
                cx,
            );
        });
        post_max_size.update(cx, |state, cx| {
            state.set_value(
                defaults.post_max_size.clone().unwrap_or_default(),
                window,
                cx,
            );
        });
        max_execution_time.update(cx, |state, cx| {
            state.set_value(
                defaults
                    .max_execution_time
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                window,
                cx,
            );
        });
        max_input_vars.update(cx, |state, cx| {
            state.set_value(
                defaults
                    .max_input_vars
                    .map(|value| value.to_string())
                    .unwrap_or_default(),
                window,
                cx,
            );
        });
        date_timezone.update(cx, |state, cx| {
            state.set_value(
                defaults.date_timezone.clone().unwrap_or_default(),
                window,
                cx,
            );
        });
        if let Some(form) = self.site_form.as_mut() {
            form.php_display_errors = defaults.display_errors.unwrap_or(true);
            form.php_extensions = defaults.extensions;
        }
        cx.notify();
    }

    pub fn set_site_form_index_php(&mut self, checked: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.site_form.as_mut() {
            if form.php_enabled {
                form.index_php = checked;
            }
        }
        cx.notify();
    }

    pub fn set_site_form_index_html(&mut self, checked: bool, cx: &mut Context<Self>) {
        if let Some(form) = self.site_form.as_mut() {
            form.index_html = checked;
        }
        cx.notify();
    }

    pub fn toggle_site_form_php(
        &mut self,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if enabled {
            let (install_root, default_php) = match &self.data {
                Ok(data) => {
                    let versions = installed_versions(&data.state, "php");
                    (
                        data.install_root.clone(),
                        default_version(&data.state, "php", &versions),
                    )
                }
                Err(_) => return,
            };
            let store = match sites::load_sites(&install_root) {
                Ok(store) => store,
                Err(err) => {
                    if let Some(form) = self.site_form.as_mut() {
                        form.error = Some(err);
                    }
                    cx.notify();
                    return;
                }
            };
            let Some(form) = self.site_form.as_mut() else {
                return;
            };
            if form.php_versions.is_empty() {
                form.error = Some("没有已安装的 PHP 版本，请先安装 PHP".into());
                cx.notify();
                return;
            }
            let port = match sites::allocate_fastcgi_port(&store) {
                Ok(port) => port,
                Err(err) => {
                    form.error = Some(err);
                    cx.notify();
                    return;
                }
            };
            if let Some(version) = default_php {
                let value = SharedString::from(version);
                let select = form.php_select.clone();
                select.update(cx, |state, cx| {
                    state.set_selected_value(&value, window, cx);
                });
            }
            form.php_enabled = true;
            form.fastcgi_port = Some(port);
            form.index_php = true;
            form.error = None;
        } else if let Some(form) = self.site_form.as_mut() {
            form.php_enabled = false;
            form.fastcgi_port = None;
            form.index_php = false;
            if !form.index_html {
                form.index_html = true;
            }
            form.error = None;
        }
        cx.notify();
    }

    pub fn open_hosts_editor(&mut self, cx: &mut Context<Self>) {
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let hosts = std::path::Path::new(&system_root)
            .join("System32")
            .join("drivers")
            .join("etc")
            .join("hosts");
        let hosts_arg = hosts.to_string_lossy().replace('\'', "''");
        let script = format!(
            "Start-Process -FilePath notepad.exe -ArgumentList '{}' -Verb RunAs",
            hosts_arg
        );
        let mut command = std::process::Command::new("powershell.exe");
        command.args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script]);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        match command.spawn() {
            Ok(_) => self.log_info("打开 hosts 编辑器"),
            Err(err) => self.set_message(true, format!("无法打开 hosts 编辑器：{err}"), cx),
        }
    }

    pub fn pick_site_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("选择站点根目录")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            let root = this.site_form.as_ref().map(|form| form.root.clone());
                            if let Some(root) = root {
                                let value = path.to_string_lossy().to_string();
                                root.update(cx, |state, cx| {
                                    state.set_value(value, window, cx);
                                });
                                if let Some(form) = this.site_form.as_mut() {
                                    form.error = None;
                                }
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        this.set_message(true, format!("选择目录失败：{err}"), cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_site_root(&mut self, site_id: &str, cx: &mut Context<Self>) {
        let root = match &self.data {
            Ok(data) => data
                .sites
                .iter()
                .find(|site| site.id == site_id)
                .map(|site| site.root.clone()),
            Err(_) => None,
        };
        let Some(root) = root else {
            return;
        };
        let path = std::path::Path::new(&root);
        if !path.is_dir() {
            self.set_message(true, format!("站点根目录不存在：{root}"), cx);
            return;
        }
        match std::process::Command::new("explorer.exe").arg(path).spawn() {
            Ok(_) => self.log_info(&format!("打开站点目录 {root}")),
            Err(err) => self.set_message(true, format!("无法打开站点目录：{err}"), cx),
        }
    }

    pub fn open_caddy_site_root(&mut self, site_id: &str, cx: &mut Context<Self>) {
        let root = match &self.data {
            Ok(data) => newenv_core::load_caddy_sites(&data.install_root)
                .ok()
                .and_then(|store| store.site(site_id).map(|site| site.root.clone())),
            Err(_) => None,
        };
        let Some(root) = root else {
            return;
        };
        let path = std::path::Path::new(&root);
        if !path.is_dir() {
            self.set_message(true, format!("站点根目录不存在：{root}"), cx);
            return;
        }
        match std::process::Command::new("explorer.exe").arg(path).spawn() {
            Ok(_) => self.log_info(&format!("打开站点目录 {root}")),
            Err(err) => self.set_message(true, format!("无法打开站点目录：{err}"), cx),
        }
    }

    pub fn submit_site_form(&mut self, cx: &mut Context<Self>) {
        let (is_new, candidate) = match self.collect_site_form(cx) {
            Ok(value) => value,
            Err((tab, err)) => {
                self.set_site_form_error_on_tab(tab, err, cx);
                return;
            }
        };
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let store_before = match sites::load_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.set_site_form_error(err, cx);
                return;
            }
        };
        let mut store_after = store_before.clone();
        if is_new {
            store_after.sites.push(candidate.clone());
        } else if let Some(slot) = store_after
            .sites
            .iter_mut()
            .find(|site| site.id == candidate.id)
        {
            *slot = candidate.clone();
        } else {
            self.set_site_form_error("站点不存在，可能已被删除".into(), cx);
            return;
        }
        let title = if is_new {
            format!("新建站点 {}", candidate.name)
        } else {
            format!("编辑站点 {}", candidate.name)
        };
        match site_runtime::apply_site_change_with_runtime(
            &self.site_runtime,
            &install_root,
            &state,
            &store_before,
            store_after,
            None,
            None,
        ) {
            Ok(warnings) => {
                self.log_info(&format!("{title}：已保存"));
                self.data = load_data();
                self.site_form = None;
                let mut text = format!("{title}：已保存");
                if !warnings.is_empty() {
                    let warning = warnings.join("；");
                    self.log_error(&warning);
                    text.push_str(&format!("（{warning}）"));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("{title} 失败：{err}"));
                self.data = load_data();
                let tab = if err.contains("PHP 配置") || err.contains("PHP 扩展") {
                    SiteFormTab::PhpConfig
                } else {
                    SiteFormTab::Basic
                };
                self.set_site_form_error_on_tab(tab, format!("保存失败：{err}"), cx);
            }
        }
    }

    fn collect_site_form(
        &self,
        cx: &mut Context<Self>,
    ) -> Result<(bool, Site), (SiteFormTab, String)> {
        let basic = |message: &str| (SiteFormTab::Basic, message.to_string());
        let form = self
            .site_form
            .as_ref()
            .ok_or_else(|| basic("站点表单未打开"))?;
        let name = form.name.read(cx).value().to_string();
        let port_text = form.port.read(cx).value().to_string();
        let port: u16 = port_text
            .trim()
            .parse()
            .map_err(|_| basic("端口必须是 1–65535 的整数"))?;
        let domains_text = form.domains.read(cx).value().to_string();
        let domains = domains_text
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| part.to_string())
            .collect::<Vec<_>>();
        let root = form.root.read(cx).value().to_string();
        let php_version = if form.php_enabled {
            form.php_select
                .read(cx)
                .selected_value()
                .map(|value| value.to_string())
        } else {
            None
        };
        if form.php_enabled && php_version.is_none() {
            return Err(basic("请选择 PHP 版本"));
        }
        if form.php_enabled && form.fastcgi_port.is_none() {
            return Err(basic("启用 PHP 时尚未分配 FastCGI 端口"));
        }
        let optional_text = |value: &str| {
            let value = value.trim();
            if value.is_empty() {
                None
            } else {
                Some(value.to_string())
            }
        };
        let required_text = |value: &str, label: &str| -> Result<String, (SiteFormTab, String)> {
            let value = value.trim();
            if value.is_empty() {
                Err((SiteFormTab::PhpConfig, format!("{label}不能为空")))
            } else {
                Ok(value.to_string())
            }
        };
        let parse_u32 = |value: &str, label: &str| -> Result<u32, (SiteFormTab, String)> {
            value.trim().parse::<u32>().map_err(|_| {
                (
                    SiteFormTab::PhpConfig,
                    format!("{label}必须是非负整数"),
                )
            })
        };
        let memory_text = form.php_memory_limit.read(cx).value().to_string();
        let upload_text = form.php_upload_max_filesize.read(cx).value().to_string();
        let post_text = form.php_post_max_size.read(cx).value().to_string();
        let max_execution_text = form.php_max_execution_time.read(cx).value().to_string();
        let max_input_vars_text = form.php_max_input_vars.read(cx).value().to_string();
        let timezone_text = form.php_date_timezone.read(cx).value().to_string();
        let (memory_limit, upload_max_filesize, post_max_size, max_execution_time, max_input_vars) =
            if form.php_enabled {
                (
                    Some(required_text(&memory_text, "内存限制")?),
                    Some(required_text(&upload_text, "上传文件大小")?),
                    Some(required_text(&post_text, "POST 大小上限")?),
                    Some(parse_u32(&max_execution_text, "最大执行时间")?),
                    Some(parse_u32(&max_input_vars_text, "输入变量上限")?),
                )
            } else {
                (
                    optional_text(&memory_text),
                    optional_text(&upload_text),
                    optional_text(&post_text),
                    max_execution_text.trim().parse::<u32>().ok(),
                    max_input_vars_text.trim().parse::<u32>().ok(),
                )
            };
        let php_config = SitePhpConfig {
            managed: true,
            extensions: form.php_extensions.clone(),
            memory_limit,
            upload_max_filesize,
            post_max_size,
            max_execution_time,
            max_input_vars,
            display_errors: Some(form.php_display_errors),
            date_timezone: optional_text(&timezone_text),
        };
        let mut php_config = php_config;
        php_config.normalize();
        if form.php_enabled {
            if let Some(version) = php_version.as_deref() {
                if let Some(php_root) = self.data.as_ref().ok().and_then(|data| {
                    sites::installed_runtime_root(&data.state, "php", version)
                }) {
                    let errors = php_site::validate_php_config(Some(&php_root), &php_config);
                    if !errors.is_empty() {
                        return Err((SiteFormTab::PhpConfig, errors.join("\n")));
                    }
                }
            }
        }
        let mut index = Vec::new();
        if form.php_enabled && form.index_php {
            index.push("index.php".to_string());
        }
        if form.index_html {
            index.push("index.html".to_string());
        }
        let mut site = Site {
            id: form.site_id.clone(),
            name,
            enabled: form.enabled,
            domains,
            listen: SiteListen {
                address: form.listen_address.clone(),
                port,
            },
            root,
            index,
            php: SitePhp {
                enabled: form.php_enabled,
                version: php_version,
                fastcgi_address: "127.0.0.1".into(),
                fastcgi_port: form.fastcgi_port,
                config: php_config,
            },
        };
        sites::normalize_site(&mut site);
        Ok((form.is_new, site))
    }

    fn set_site_form_error_on_tab(
        &mut self,
        tab: SiteFormTab,
        error: String,
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = self.site_form.as_mut() {
            form.active_tab = tab;
            form.error = Some(error);
        }
        cx.notify();
    }

    fn set_site_form_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.set_site_form_error_on_tab(SiteFormTab::Basic, error, cx);
    }

    pub fn close_site_error(&mut self, cx: &mut Context<Self>) {
        self.site_error = None;
        cx.notify();
    }

    fn show_site_error(&mut self, title: String, message: String, cx: &mut Context<Self>) {
        self.site_error = Some(SiteErrorState { title, message });
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn toggle_site_enabled(
        &mut self,
        site_id: &str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let store_before = match sites::load_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.show_site_error("读取站点配置失败".into(), err, cx);
                return;
            }
        };
        let Some(site) = store_before.sites.iter().find(|site| site.id == site_id).cloned()
        else {
            return;
        };
        let site_name = site.name.clone();
        if site.enabled == enabled {
            return;
        }
        let action = if enabled { "启用" } else { "禁用" };
        let title = format!("{action}站点 {site_name}");
        let mut store_after = store_before.clone();
        let Some(slot) = store_after.sites.iter_mut().find(|item| item.id == site_id) else {
            return;
        };
        slot.enabled = enabled;
        match site_runtime::apply_site_change_with_runtime(
            &self.site_runtime,
            &install_root,
            &state,
            &store_before,
            store_after,
            None,
            None,
        ) {
            Ok(warnings) => {
                self.log_info(&format!("{title}：配置与运行状态已更新"));
                self.data = load_data();
                let done = if enabled { "已启用" } else { "已禁用" };
                let mut text = format!("站点 {site_name} {done}");
                if !warnings.is_empty() {
                    let warning = warnings.join("；");
                    self.log_error(&warning);
                    text.push_str(&format!("（{warning}）"));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("{title} 失败：{err}"));
                self.data = load_data();
                self.show_site_error(format!("{title} 失败"), err, cx);
            }
        }
    }

    pub fn caddy_start(&mut self, cx: &mut Context<Self>) {
        self.run_caddy_action("start", cx);
    }

    pub fn caddy_restart(&mut self, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        match self.caddy_runtime.reload(&install_root, &state) {
            Ok(()) => {
                self.log_info("Caddy 配置已重新加载");
                self.set_message(false, "Caddy 配置已重新加载".to_string(), cx);
            }
            Err(err) => {
                self.log_error(&format!("Caddy 重载失败：{err}"));
                self.show_site_error("Caddy 重载失败".to_string(), err.to_string(), cx);
            }
        }
    }

    pub fn caddy_stop(&mut self, cx: &mut Context<Self>) {
        self.run_caddy_action("stop", cx);
    }

    fn run_caddy_action(&mut self, action: &str, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let result = if action == "start" {
            self.caddy_runtime.start(&install_root, &state)
        } else {
            self.caddy_runtime.stop(&install_root, &state)
        };
        let done = if action == "start" { "已启动" } else { "已停止" };
        match result {
            Ok(()) => {
                self.log_info(&format!("Caddy {done}"));
                self.set_message(false, format!("Caddy {done}"), cx);
            }
            Err(err) => {
                self.log_error(&format!("Caddy 操作失败：{err}"));
                self.show_site_error("Caddy 操作失败".to_string(), err.to_string(), cx);
            }
        }
    }

    pub fn open_new_caddy_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => {
                if newenv_core::active_caddy_version(&data.state).is_none() {
                    self.set_message(
                        true,
                        "请先在「环境 → Caddy」启用一个已安装的 Caddy 版本".into(),
                        cx,
                    );
                    return;
                }
                (data.install_root.clone(), data.state.clone())
            }
            Err(_) => return,
        };
        let store = match newenv_core::load_caddy_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.set_message(true, err, cx);
                return;
            }
        };
        let php_versions = installed_versions(&state, "php");
        let php_default = default_version(&state, "php", &php_versions);
        let php_select = new_version_select(window, cx, &php_versions, php_default.as_deref());
        self.caddy_form = Some(views::caddy_sites::CaddyFormState {
            is_new: true,
            site_id: newenv_core::generate_site_id(&store),
            name: new_input(window, cx, "", ""),
            enabled: false,
            address: "127.0.0.1".into(),
            port: new_input(window, cx, "8080", ""),
            domains: new_input(window, cx, "", "demo.test（可选，逗号或空格分隔）"),
            root: new_input(window, cx, "", ""),
            index: new_input(window, cx, "index.html", ""),
            php_enabled: false,
            php_select,
            fastcgi_port: None,
            php_config: SitePhpConfig::default(),
            error: None,
        });
        self.caddy_delete = None;
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn open_edit_caddy_form(
        &mut self,
        site_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let store = match newenv_core::load_caddy_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.set_message(true, err, cx);
                return;
            }
        };
        let Some(site) = store.site(site_id).cloned() else {
            self.set_message(true, "站点不存在".into(), cx);
            return;
        };
        let php_versions = installed_versions(&state, "php");
        let php_select = new_version_select(window, cx, &php_versions, site.php.version.as_deref());
        self.caddy_form = Some(views::caddy_sites::CaddyFormState {
            is_new: false,
            site_id: site.id.clone(),
            name: new_input(window, cx, &site.name, ""),
            enabled: site.enabled,
            address: site.address.clone(),
            port: new_input(window, cx, &site.port.to_string(), ""),
            domains: new_input(
                window,
                cx,
                &site.domains.join(", "),
                "demo.test（可选，逗号或空格分隔）",
            ),
            root: new_input(window, cx, &site.root, ""),
            index: new_input(window, cx, &site.index.join(", "), ""),
            php_enabled: site.php.enabled,
            php_select,
            fastcgi_port: site.php.fastcgi_port,
            php_config: site.php.config.clone(),
            error: None,
        });
        self.caddy_delete = None;
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn close_caddy_form(&mut self, cx: &mut Context<Self>) {
        self.caddy_form = None;
        cx.notify();
    }

    pub fn set_caddy_form_address(&mut self, address: &str, cx: &mut Context<Self>) {
        if let Some(form) = self.caddy_form.as_mut() {
            form.address = address.to_string();
        }
        cx.notify();
    }

    pub fn toggle_caddy_form_php(&mut self, enabled: bool, cx: &mut Context<Self>) {
        let store = self
            .data
            .as_ref()
            .ok()
            .map(|data| newenv_core::load_caddy_sites(&data.install_root).unwrap_or_default())
            .unwrap_or_default();
        let allocated = if enabled && self.caddy_form.as_ref().and_then(|f| f.fastcgi_port).is_none() {
            newenv_core::caddy_allocate_fastcgi_port(&store).ok()
        } else {
            None
        };
        if let Some(form) = self.caddy_form.as_mut() {
            form.php_enabled = enabled;
            if enabled && form.fastcgi_port.is_none() {
                form.fastcgi_port = allocated;
            }
        }
        cx.notify();
    }

    pub fn pick_caddy_root(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(SharedString::from("选择站点根目录")),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = receiver.await;
            let _ = this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.into_iter().next() {
                            let root = this.caddy_form.as_ref().map(|form| form.root.clone());
                            if let Some(root) = root {
                                let value = path.to_string_lossy().to_string();
                                root.update(cx, |state, cx| {
                                    state.set_value(value, window, cx);
                                });
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        this.set_message(true, format!("选择目录失败：{err}"), cx);
                    }
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn collect_caddy_form(&self, cx: &mut Context<Self>) -> Result<(bool, newenv_core::CaddySite), String> {
        let form = self
            .caddy_form
            .as_ref()
            .ok_or_else(|| "站点表单未打开".to_string())?;
        let name = form.name.read(cx).value().to_string();
        let port: u16 = form
            .port
            .read(cx)
            .value()
            .to_string()
            .trim()
            .parse()
            .map_err(|_| "端口必须是 1–65535 的整数".to_string())?;
        let domains = form
            .domains
            .read(cx)
            .value()
            .to_string()
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| part.to_string())
            .collect::<Vec<_>>();
        let root = form.root.read(cx).value().to_string();
        let index = form
            .index
            .read(cx)
            .value()
            .to_string()
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|part| !part.is_empty())
            .map(|part| part.to_string())
            .collect::<Vec<_>>();
        let php = if form.php_enabled {
            let version = form
                .php_select
                .read(cx)
                .selected_value()
                .map(|value| value.to_string());
            let fastcgi_port = match form.fastcgi_port {
                Some(port) => Some(port),
                None => {
                    let store = newenv_core::load_caddy_sites(&self.install_root_for_form())
                        .unwrap_or_default();
                    newenv_core::caddy_allocate_fastcgi_port(&store).ok()
                }
            };
            newenv_core::CaddySitePhp {
                enabled: true,
                version,
                fastcgi_address: "127.0.0.1".to_string(),
                fastcgi_port,
                config: form.php_config.clone(),
            }
        } else {
            newenv_core::CaddySitePhp {
                enabled: false,
                version: None,
                fastcgi_address: "127.0.0.1".to_string(),
                fastcgi_port: None,
                config: form.php_config.clone(),
            }
        };
        Ok((
            form.is_new,
            newenv_core::CaddySite {
                id: form.site_id.clone(),
                name,
                enabled: form.enabled,
                address: form.address.clone(),
                port,
                domains,
                root,
                index,
                php,
            },
        ))
    }

    fn install_root_for_form(&self) -> std::path::PathBuf {
        self.data
            .as_ref()
            .map(|data| data.install_root.clone())
            .unwrap_or_default()
    }

    pub fn submit_caddy_form(&mut self, cx: &mut Context<Self>) {
        let (_is_new, candidate) = match self.collect_caddy_form(cx) {
            Ok(value) => value,
            Err(err) => {
                if let Some(form) = self.caddy_form.as_mut() {
                    form.error = Some(err);
                }
                cx.notify();
                return;
            }
        };
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        match newenv_core::caddy_save_site(&install_root, &state, &self.caddy_runtime, &candidate) {
            Ok(()) => {
                self.log_info(&format!("保存 Caddy 站点 {}", candidate.name));
                self.data = load_data();
                self.caddy_form = None;
                self.set_message(false, format!("站点 {} 已保存", candidate.name), cx);
            }
            Err(errors) => {
                let message = errors.join("\n");
                self.log_error(&format!("保存 Caddy 站点失败：{message}"));
                if let Some(form) = self.caddy_form.as_mut() {
                    form.error = Some(message);
                }
                cx.notify();
            }
        }
    }

    pub fn toggle_caddy_enabled(
        &mut self,
        site_id: &str,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        match newenv_core::caddy_set_site_enabled(
            &install_root,
            &state,
            &self.caddy_runtime,
            site_id,
            enabled,
        ) {
            Ok(()) => {
                self.data = load_data();
                let action = if enabled { "已启用" } else { "已停用" };
                self.set_message(false, format!("站点 {site_id} {action}"), cx);
            }
            Err(err) => {
                self.show_site_error(
                    if enabled { "启用站点失败" } else { "停用站点失败" }.to_string(),
                    err,
                    cx,
                );
            }
        }
    }

    pub fn request_delete_caddy(&mut self, site_id: &str, cx: &mut Context<Self>) {
        let name = match &self.data {
            Ok(data) => newenv_core::load_caddy_sites(&data.install_root)
                .ok()
                .and_then(|store| store.site(site_id).map(|site| site.name.clone())),
            Err(_) => None,
        };
        if let Some(name) = name {
            self.caddy_delete = Some(views::caddy_sites::CaddyDeleteState {
                site_id: site_id.to_string(),
                name,
            });
            self.reset_site_modal_position();
            cx.notify();
        }
    }

    pub fn cancel_delete_caddy(&mut self, cx: &mut Context<Self>) {
        self.caddy_delete = None;
        cx.notify();
    }

    pub fn confirm_delete_caddy(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.caddy_delete.take() else {
            return;
        };
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        match newenv_core::caddy_remove_site(&install_root, &state, &self.caddy_runtime, &pending.site_id) {
            Ok(()) => {
                self.log_info(&format!("删除 Caddy 站点 {}", pending.name));
                self.data = load_data();
                self.set_message(false, format!("站点 {} 已删除", pending.name), cx);
            }
            Err(err) => {
                self.show_site_error("删除站点失败".to_string(), err, cx);
            }
        }
    }

    /// Select the globally active Caddy version (same as 环境 → Caddy).
    pub fn select_caddy_version(
        &mut self,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        let install_root = self
            .data
            .as_ref()
            .ok()
            .map(|data| data.install_root.clone());
        if let Some(install_root) = &install_root {
            if self.caddy_runtime.status(install_root).state
                == newenv_core::CaddyProcessState::Running
            {
                self.set_message(true, "请先停止 Caddy 再切换版本".into(), cx);
                return;
            }
        }
        let same_active = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.state.active.get("caddy"))
            .is_some_and(|key| key.version == version && key.variant == variant);
        if same_active {
            return;
        }
        match newenv_core::use_caddy(version, variant) {
            Ok(_) => {
                self.log_info(&format!("启用 Caddy {version}"));
                self.data = load_data();
                self.set_message(false, format!("已启用 Caddy {version}"), cx);
            }
            Err(err) => {
                self.log_error(&format!("启用 Caddy {version} 失败：{err}"));
                self.set_message(true, format!("启用 Caddy 失败：{err}"), cx);
            }
        }
    }

    pub fn start_tomcat_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_tomcat_action(GlobalTomcatAction::Start, cx);
    }

    pub fn restart_tomcat_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_tomcat_action(GlobalTomcatAction::Restart, cx);
    }

    pub fn stop_tomcat_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_tomcat_action(GlobalTomcatAction::Stop, cx);
    }

    fn run_global_tomcat_action(
        &mut self,
        action: GlobalTomcatAction,
        cx: &mut Context<Self>,
    ) {
        let state = match &self.data {
            Ok(data) => data.state.clone(),
            Err(_) => return,
        };
        let (title, message, result) = match action {
            GlobalTomcatAction::Start => (
                "启动 Tomcat",
                "Tomcat 正在启动…",
                self.tomcat_runtime.start(&state),
            ),
            GlobalTomcatAction::Restart => (
                "重启 Tomcat",
                "Tomcat 正在重启…",
                self.tomcat_runtime.restart(&state),
            ),
            GlobalTomcatAction::Stop => (
                "停止 Tomcat",
                "Tomcat 已停止",
                self.tomcat_runtime.stop(&state),
            ),
        };
        match result {
            Ok(()) => {
                self.log_info(&format!("{title}：{message}"));
                self.data = load_data();
                self.set_message(false, message.to_string(), cx);
            }
            Err(err) => {
                self.log_error(&format!("{title} 失败：{err}"));
                self.data = load_data();
                self.show_site_error(format!("{title} 失败"), err, cx);
            }
        }
    }

    pub fn open_tomcat_webapps(&mut self, cx: &mut Context<Self>) {
        self.open_tomcat_dir("webapps", cx);
    }

    pub fn open_tomcat_conf(&mut self, cx: &mut Context<Self>) {
        self.open_tomcat_dir("conf", cx);
    }

    pub fn open_tomcat_logs(&mut self, cx: &mut Context<Self>) {
        self.open_tomcat_dir("logs", cx);
    }

    fn open_tomcat_dir(&mut self, subdir: &str, cx: &mut Context<Self>) {
        let root = match &self.data {
            Ok(data) => tomcat_runtime::active_tomcat_root(&data.state),
            Err(_) => None,
        };
        let Some(root) = root else {
            self.set_message(
                true,
                "请先在「网站 → Tomcat」启用一个 Tomcat 版本".into(),
                cx,
            );
            return;
        };
        let path = root.join(subdir);
        if !path.is_dir() {
            self.set_message(true, format!("Tomcat 目录不存在：{}", path.display()), cx);
            return;
        }
        match std::process::Command::new("explorer.exe").arg(&path).spawn() {
            Ok(_) => self.log_info(&format!("打开 Tomcat 目录 {}", path.display())),
            Err(err) => self.set_message(true, format!("无法打开 Tomcat 目录：{err}"), cx),
        }
    }

    pub fn start_mariadb(&mut self, cx: &mut Context<Self>) {
        self.run_mariadb_action("start", cx);
    }

    pub fn restart_mariadb(&mut self, cx: &mut Context<Self>) {
        self.run_mariadb_action("restart", cx);
    }

    pub fn stop_mariadb(&mut self, cx: &mut Context<Self>) {
        self.run_mariadb_action("stop", cx);
    }

    fn run_mariadb_action(&mut self, action: &str, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.mariadb_ui.busy.is_some() { return; }
        let result = match action {
            "start" => self.database_runtime().start(&install_root, &state),
            "restart" => self.database_runtime().restart(&install_root, &state),
            _ => self.database_runtime().stop(&install_root, &state),
        };
        let verb = match action {
            "start" => "启动",
            "restart" => "重启",
            _ => "停止",
        };
        let title = format!("{verb} {}", self.tab.label());
        match result {
            Ok(()) => {
                let message = format!("{} 正在{verb}…", self.tab.label());
                self.log_info(&format!("{title}：{message}"));
                self.data = load_data();
                self.set_message(false, message.to_string(), cx);
            }
            Err(err) => {
                self.log_error(&format!("{title} 失败：{err}"));
                self.data = load_data();
                if err.ends_with("已被占用") {
                    self.set_message(true, err, cx);
                } else {
                    self.show_site_error(format!("{title} 失败"), err, cx);
                }
            }
        }
    }

    pub fn select_mariadb_tab(
        &mut self,
        tab: views::runtimes::MariaDbTab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.mariadb_ui.active_tab == tab {
            return;
        }
        self.cancel_database_drop(cx);
        self.mariadb_ui.active_tab = tab;
        match tab {
            views::runtimes::MariaDbTab::Users | views::runtimes::MariaDbTab::Databases => {
                self.refresh_mariadb_lists(cx);
            }
            views::runtimes::MariaDbTab::Config => {
                // Sync the config inputs with the persisted settings so the
                // page reflects a previously changed port / bind address.
                if let Ok(data) = &self.data {
                    let config = match newenv_core::mariadb_runtime::load_settings(&data.database_paths(self.tab)) {
                        Ok(config) => config,
                        Err(err) => {
                            self.set_message(true, err, cx);
                            return;
                        }
                    };
                    self.mariadb_ui.bind_address = config.bind_address.clone();
                    let port_text = config.port.to_string();
                    self.mariadb_ui.port_input.update(cx, |input, cx| {
                        input.set_value(port_text, window, cx);
                    });
                }
            }
        }
        cx.notify();
    }


    pub fn open_license(&mut self, third_party: bool, cx: &mut Context<Self>) {
        let Ok(data) = &self.data else { return };
        let path = data.install_root.join(if third_party { "THIRD-PARTY-NOTICES.txt" } else { "LICENSE" });
        self.open_database_path(&path, cx);
    }

    pub fn recheck_libraries(&mut self, cx: &mut Context<Self>) {
        if let Ok(data) = self.data.as_mut() {
            data.libraries = newenv_core::library_statuses();
        }
        cx.notify();
    }

    pub fn open_database_path(&mut self, path: &std::path::Path, cx: &mut Context<Self>) {
        let program = if path.is_dir() {
            "explorer.exe"
        } else if path.is_file() {
            "notepad.exe"
        } else {
            self.set_message(true, "文件或目录不存在".into(), cx);
            return;
        };
        if let Err(e) = std::process::Command::new(program).arg(path).spawn() {
            self.set_message(true, format!("打开失败：{e}"), cx);
        }
    }

    pub fn set_mariadb_bind_address(&mut self, address: &str, cx: &mut Context<Self>) {
        self.mariadb_ui.bind_address = address.to_string();
        cx.notify();
    }

    /// Apply the port / bind-address settings from the Config tab.
    pub fn apply_mariadb_settings(&mut self, cx: &mut Context<Self>) {
        if self.tab == RuntimeTab::MySql && !self.data.as_ref().ok()
            .and_then(|d| d.state.active.get("mysql")).is_some_and(|k| newenv_core::mysql_runtime::supported(&k.version)) {
            self.set_message(true, "请先选择 MySQL 版本".into(), cx);
            return;
        }
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.mariadb_ui.busy.is_some() {
            return;
        }
        let Some(entry) = install_root.entry(&state) else {
            self.set_message(
                true,
                "请先启用数据库版本".into(),
                cx,
            );
            return;
        };
        let port_text = self.mariadb_ui.port_input.read(cx).value().to_string();
        let Ok(port) = port_text.trim().parse::<u16>() else {
            self.set_message(true, "端口必须是 1–65535 的整数".into(), cx);
            return;
        };
        let bind = self.mariadb_ui.bind_address.clone();
        let current = match newenv_core::mariadb_runtime::load_settings(&install_root) {
            Ok(config) => config,
            Err(err) => {
                self.set_message(true, err, cx);
                return;
            }
        };
        if port == current.port && bind == current.bind_address {
            return;
        }
        let state_now = self.database_runtime().status(&install_root, &state).state;
        if matches!(state_now, MariaDbState::Starting | MariaDbState::Stopping | MariaDbState::Initializing) {
            self.set_message(true, "请等待当前操作完成".into(), cx);
            return;
        }
        let was_running = state_now == MariaDbState::Running;
        match newenv_core::mariadb_runtime::set_settings(&install_root, &entry.path, port, &bind) {
            Ok(_) => {
                self.log_info(&format!("更新数据库配置：端口 {port}，监听 {bind}"));
                if was_running {
                    // Show "重启中" while the apply-triggered restart is in
                    // flight; the poll task clears it once Running/Error.
                    self.mariadb_ui.busy = Some(MariaDbBusy::Restarting);
                    if let Err(err) = self.database_runtime().restart(&install_root, &state) {
                        self.mariadb_ui.busy = None;
                        self.log_error(&format!("重启数据库失败：{err}"));
                        self.set_message(true, format!("配置已保存，但重启失败：{err}"), cx);
                    }
                } else {
                    self.set_message(false, "已保存".into(), cx);
                }
                self.data = load_data();
            }
            Err(err) => {
                self.log_error(&err);
                self.set_message(true, err, cx);
            }
        }
        cx.notify();
    }

    pub fn refresh_mariadb_lists(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::Database || !self.tab.is_managed_db() { return; }
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.database_runtime().status(&install_root, &state).state != MariaDbState::Running {
            self.mariadb_ui.users.clear();
            self.mariadb_ui.databases.clear();
            cx.notify();
            return;
        }
        // Run the client invocations off the UI thread: spawning mariadb.exe
        // twice synchronously on every tab switch froze the page.
        let (tx, rx) = async_channel::unbounded();
        std::thread::spawn(move || {
            let mut error: Option<String> = None;
            let users = match newenv_core::mariadb_runtime::list_users(&install_root, &state) {
                Ok(users) => users,
                Err(err) => {
                    error = Some(err);
                    Vec::new()
                }
            };
            let mut owners = std::collections::BTreeMap::new();
            let result = if install_root.is_postgres() {
                newenv_core::postgresql_runtime::databases(&install_root, &state).map(|rows| {
                    owners = rows;
                    owners.keys().cloned().collect::<Vec<_>>()
                })
            } else {
                newenv_core::mariadb_runtime::list_databases(&install_root, &state)
            };
            let databases = match result {
                    Ok(databases) => databases,
                    Err(err) => {
                        if error.is_none() {
                            error = Some(err);
                        }
                        Vec::new()
                    }
                };
            let _ = tx.send_blocking((users, databases, owners, error));
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok((users, databases, owners, error)) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    // Keep the existing order (so newly added entries stay at
                    // the bottom) and append any entries not seen before.
                    this.mariadb_ui.owners = owners;
                    let old_users = std::mem::take(&mut this.mariadb_ui.users);
                    this.mariadb_ui.users =
                        merge_users_order(old_users, users);
                    let old_dbs = std::mem::take(&mut this.mariadb_ui.databases);
                    this.mariadb_ui.databases = merge_databases_order(old_dbs, databases);
                    if let Some(error) = error {
                        this.log_error(&format!("查询数据库信息失败：{error}"));
                        this.set_message(true, format!("查询数据库信息失败：{error}"), cx);
                    }
                    cx.notify();
                });
            }
        });
        self.mariadb_refresh_task = Some(task);
        cx.notify();
    }

    pub fn open_new_mariadb_user_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mariadb_user_form = Some(views::runtimes::MariaDbUserFormState {
            is_new: true,
            edit_user: String::new(),
            edit_host: String::new(),
            user: new_input(window, cx, "", ""),
            host: new_input(window, cx, if self.tab == RuntimeTab::Postgres { "" } else { "localhost" }, ""),
            password: new_input(window, cx, "", ""),
            error: None,
        });
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn open_edit_mariadb_user_form(
        &mut self,
        user: &str,
        host: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.mariadb_user_form = Some(views::runtimes::MariaDbUserFormState {
            is_new: false,
            edit_user: user.to_string(),
            edit_host: host.to_string(),
            user: new_input(window, cx, user, ""),
            host: new_input(window, cx, host, ""),
            password: new_input(window, cx, "", ""),
            error: None,
        });
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn close_mariadb_user_form(&mut self, cx: &mut Context<Self>) {
        self.mariadb_user_form = None;
        cx.notify();
    }

    pub fn generate_mariadb_user_form_password(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let password = newenv_core::mariadb_runtime::generate_password();
        if let Some(form) = self.mariadb_user_form.as_ref() {
            form.password.update(cx, |state, cx| {
                state.set_value(password.clone(), window, cx);
            });
        }
        cx.write_to_clipboard(ClipboardItem::new_string(password));
    }

    pub fn submit_mariadb_user_form(&mut self, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        let Some(form) = self.mariadb_user_form.as_ref() else {
            return;
        };
        if self.mariadb_ui.busy.is_some() {
            return;
        }
        let user = form.user.read(cx).value().trim().to_string();
        let host = form.host.read(cx).value().trim().to_string();
        let password = form.password.read(cx).value().trim().to_string();
        let is_new = form.is_new;
        let edit_user = form.edit_user.clone();
        let edit_host = form.edit_host.clone();

        if is_new {
            if user.is_empty() {
                self.set_mariadb_user_form_error("用户名不能为空".into(), cx);
                return;
            }
            if !install_root.is_postgres() && host.is_empty() {
                self.set_mariadb_user_form_error("主机不能为空".into(), cx);
                return;
            }
            if password.len() < 8 {
                self.set_mariadb_user_form_error("密码至少 8 位".into(), cx);
                return;
            }
            self.mariadb_ui.busy = Some(MariaDbBusy::CreatingUser);
            cx.notify();
            let (tx, rx) = async_channel::unbounded::<Result<(), String>>();
            let thread_install_root = install_root.clone();
            let thread_state = state.clone();
            let account = if host.is_empty() { user.clone() } else { format!("{user}@{host}") };
            let thread_user = user.clone();
            let thread_host = host.clone();
            std::thread::spawn(move || {
                let result = newenv_core::mariadb_runtime::create_user(
                    &thread_install_root,
                    &thread_state,
                    &thread_user,
                    &thread_host,
                    &password,
                );
                let _ = tx.send_blocking(result);
            });
            let task = cx.spawn(async move |this, cx| {
                if let Ok(result) = rx.recv().await {
                    let _ = this.update(cx, |this, cx| {
                        this.mariadb_ui.busy = None;
                        match result {
                            Ok(()) => {
                                this.mariadb_user_form = None;
                                this.log_info(&format!("已创建用户 {account}"));
                                this.set_message(
                                    false,
                                    format!("已创建用户 {account}"),
                                    cx,
                                );
                                this.refresh_mariadb_lists(cx);
                            }
                            Err(err) => {
                                this.set_mariadb_user_form_error(
                                    format!("创建用户失败：{err}"),
                                    cx,
                                );
                            }
                        }
                        cx.notify();
                    });
                }
            });
            self.mariadb_reset_task = Some(task);
            return;
        }

        // Edit: change password. Root goes through the reset-capable path.
        if password.len() < 8 {
            self.set_mariadb_user_form_error("密码至少 8 位".into(), cx);
            return;
        }
        let is_root = edit_user == if install_root.is_postgres() { "postgres" } else { "root" };
        let current = match newenv_core::mariadb_runtime::load_settings(&install_root) {
            Ok(config) => config,
            Err(err) => {
                self.set_message(true, err, cx);
                return;
            }
        };
        if is_root && password == current.root_password {
            self.mariadb_user_form = None;
            cx.notify();
            return;
        }
        let was_running = self
            .database_runtime()
            .status(&install_root, &state)
            .state
            == MariaDbState::Running;
        self.mariadb_ui.busy = Some(MariaDbBusy::ChangingPassword);
        cx.notify();
        let runtime = self.database_runtime().clone();
        let target_runtime = runtime.clone();
        let (tx, rx) = async_channel::unbounded::<Result<(), String>>();
        let thread_install_root = install_root.clone();
        let thread_state = state.clone();
        let account = if edit_host.is_empty() { edit_user.clone() } else { format!("{edit_user}@{edit_host}") };
        let thread_edit_user = edit_user.clone();
        let thread_edit_host = edit_host.clone();
        std::thread::spawn(move || {
            let result = if is_root {
                newenv_core::mariadb_runtime::change_or_reset_root_password(
                    &thread_install_root,
                    &thread_state,
                    &runtime,
                    &password,
                )
                .map(|_| ())
            } else {
                newenv_core::mariadb_runtime::change_user_password(
                    &thread_install_root,
                    &thread_state,
                    &thread_edit_user,
                    &thread_edit_host,
                    &password,
                )
            };
            let _ = tx.send_blocking(result);
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.mariadb_ui.busy = None;
                    match result {
                        Ok(()) => {
                            this.mariadb_user_form = None;
                            this.log_info(&format!(
                                "已修改用户 {account} 的密码"
                            ));
                            if is_root && was_running {
                                let state_now = target_runtime
                                    .status(&install_root, &state)
                                    .state;
                                if state_now != MariaDbState::Running {
                                    this.mariadb_ui.busy = Some(MariaDbBusy::Restarting);
                                    if let Err(err) =
                                        target_runtime.start(&install_root, &state)
                                    {
                                        this.mariadb_ui.busy = None;
                                        this.log_error(&format!("重启数据库失败：{err}"));
                                        this.set_message(
                                            true,
                                            format!("密码已修改，但启动失败：{err}"),
                                            cx,
                                        );
                                    }
                                }
                            }
                            if is_root {
                                this.set_message(false, format!("{account} 密码已修改"), cx);
                            } else {
                                this.set_message(
                                    false,
                                    format!("已修改 {account} 的密码"),
                                    cx,
                                );
                            }
                            this.refresh_mariadb_lists(cx);
                        }
                        Err(err) => {
                            this.set_mariadb_user_form_error(
                                format!("修改密码失败：{err}"),
                                cx,
                            );
                        }
                    }
                    cx.notify();
                });
            }
        });
        self.mariadb_reset_task = Some(task);
    }

    fn set_mariadb_user_form_error(&mut self, message: String, cx: &mut Context<Self>) {
        if let Some(form) = self.mariadb_user_form.as_mut() {
            form.error = Some(message);
        }
        cx.notify();
    }

    pub fn delete_mariadb_user(&mut self, user: &str, host: &str, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.mariadb_ui.busy.is_some() {
            return;
        }
        let user = user.to_string();
        let host = host.to_string();
        self.mariadb_ui.busy = Some(MariaDbBusy::DropUser);
        cx.notify();
        let (tx, rx) = async_channel::unbounded::<Result<(), String>>();
        let account = if host.is_empty() { user.clone() } else { format!("{user}@{host}") };
        let drop_user = user.clone();
        let drop_host = host.clone();
        std::thread::spawn(move || {
            let result = newenv_core::mariadb_runtime::drop_user(
                &install_root,
                &state,
                &drop_user,
                &drop_host,
            );
            let _ = tx.send_blocking(result);
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.mariadb_ui.busy = None;
                    match result {
                        Ok(()) => {
                            this.log_info(&format!("已删除用户 {account}"));
                            this.set_message(false, format!("已删除用户 {account}"), cx);
                            this.refresh_mariadb_lists(cx);
                        }
                        Err(err) => {
                            this.log_error(&format!("删除用户失败：{err}"));
                            this.set_message(true, format!("删除用户失败：{err}"), cx);
                        }
                    }
                    cx.notify();
                });
            }
        });
        self.mariadb_reset_task = Some(task);
    }

    pub fn open_mariadb_db_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mariadb_db_form = Some(views::runtimes::MariaDbDatabaseFormState {
            name: new_input(window, cx, "", ""),
            bind_user: None,
            error: None,
        });
        self.reset_site_modal_position();
        cx.notify();
    }

    pub fn close_mariadb_db_form(&mut self, cx: &mut Context<Self>) {
        self.mariadb_db_form = None;
        cx.notify();
    }

    pub fn set_mariadb_db_form_bind_user(
        &mut self,
        value: Option<(String, String)>,
        cx: &mut Context<Self>,
    ) {
        if let Some(form) = self.mariadb_db_form.as_mut() {
            form.bind_user = value;
        }
        cx.notify();
    }

    pub fn submit_mariadb_db_form(&mut self, cx: &mut Context<Self>) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.mariadb_ui.busy.is_some() {
            return;
        }
        let Some(form) = self.mariadb_db_form.as_ref() else {
            return;
        };
        let name = form.name.read(cx).value().trim().to_string();
        let bind_user = form.bind_user.clone();
        if name.is_empty() {
            if let Some(form) = self.mariadb_db_form.as_mut() {
                form.error = Some("请输入数据库名".into());
            }
            cx.notify();
            return;
        }
        if is_reserved_db(install_root.is_postgres(), &name) {
            if let Some(form) = self.mariadb_db_form.as_mut() {
                form.error = Some(format!("{name} 是自带数据库名，请换一个"));
            }
            cx.notify();
            return;
        }
        self.mariadb_ui.busy = Some(MariaDbBusy::CreatingDatabase);
        cx.notify();
        let (tx, rx) = async_channel::unbounded::<Result<(), String>>();
        let sql_name = name.clone();
        std::thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                if install_root.is_postgres() {
                    let owner = bind_user.as_ref().map_or("postgres", |(user, _)| user.as_str());
                    return newenv_core::postgresql_runtime::create_database(&install_root, &state, &sql_name, owner);
                }
                newenv_core::mariadb_runtime::create_database(&install_root, &state, &sql_name)?;
                if let Some((user, host)) = bind_user {
                    newenv_core::mariadb_runtime::bind_user_to_database(
                        &install_root,
                        &state,
                        &sql_name,
                        &user,
                        &host,
                    )
                    .map_err(|err| format!("数据库已创建，但绑定用户失败：{err}"))?;
                }
                Ok(())
            })();
            let _ = tx.send_blocking(result);
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.mariadb_ui.busy = None;
                    match result {
                        Ok(()) => {
                            this.mariadb_db_form = None;
                            this.log_info(&format!("已创建数据库 {name}"));
                            this.set_message(false, format!("已创建数据库 {name}"), cx);
                            this.refresh_mariadb_lists(cx);
                        }
                        Err(err) => {
                            if let Some(form) = this.mariadb_db_form.as_mut() {
                                form.error = Some(format!("创建数据库失败：{err}"));
                            }
                        }
                    }
                    cx.notify();
                });
            }
        });
        self.mariadb_reset_task = Some(task);
    }


    pub fn cancel_database_drop(&mut self, cx: &mut Context<Self>) {
        self.mariadb_ui.pending_drop = None;
        cx.notify();
    }

    pub fn drop_mariadb_database(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.mariadb_ui.pending_drop.as_deref() != Some(name) {
            self.mariadb_ui.pending_drop = Some(name.to_string());
            cx.notify();
            return;
        }
        self.mariadb_ui.pending_drop = None;
        let (install_root, state) = match &self.data {
            Ok(data) => (data.database_paths(self.tab), data.state.clone()),
            Err(_) => return,
        };
        if self.mariadb_ui.busy.is_some() {
            return;
        }
        if is_reserved_db(install_root.is_postgres(), name) {
            self.set_message(true, format!("{name} 是自带数据库，不允许删除"), cx);
            return;
        }
        let name = name.to_string();
        self.mariadb_ui.busy = Some(MariaDbBusy::DropDatabase);
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<Result<(), String>>();
        let sql_name = name.clone();
        std::thread::spawn(move || {
            let result = newenv_core::mariadb_runtime::drop_database(&install_root, &state, &sql_name);
            let _ = tx.send_blocking(result);
        });
        let task = cx.spawn(async move |this, cx| {
            if let Ok(result) = rx.recv().await {
                let _ = this.update(cx, |this, cx| {
                    this.mariadb_ui.busy = None;
                    match result {
                        Ok(()) => {
                            this.log_info(&format!("已删除数据库 {name}"));
                            this.set_message(false, format!("已删除数据库 {name}"), cx);
                            this.refresh_mariadb_lists(cx);
                        }
                        Err(err) => {
                            this.log_error(&format!("删除数据库失败：{err}"));
                            this.set_message(true, format!("删除数据库失败：{err}"), cx);
                        }
                    }
                    cx.notify();
                });
            }
        });
        self.mariadb_reset_task = Some(task);
    }

    pub fn start_nginx_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_nginx_action(GlobalNginxAction::Start, cx);
    }

    pub fn restart_nginx_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_nginx_action(GlobalNginxAction::Restart, cx);
    }

    pub fn stop_nginx_global(&mut self, cx: &mut Context<Self>) {
        self.run_global_nginx_action(GlobalNginxAction::Stop, cx);
    }

    fn run_global_nginx_action(
        &mut self,
        action: GlobalNginxAction,
        cx: &mut Context<Self>,
    ) {
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let store = match sites::load_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.show_site_error("读取站点配置失败".into(), err, cx);
                return;
            }
        };
        let (title, done, result) = match action {
            GlobalNginxAction::Start => (
                "启动 Nginx",
                "已启动",
                site_runtime::start_global_nginx(
                    &self.site_runtime,
                    &install_root,
                    &state,
                    &store,
                ),
            ),
            GlobalNginxAction::Restart => (
                "重启 Nginx",
                "已重启",
                site_runtime::restart_global_nginx(
                    &self.site_runtime,
                    &install_root,
                    &state,
                    &store,
                ),
            ),
            GlobalNginxAction::Stop => (
                "停止 Nginx",
                "已停止",
                site_runtime::stop_global_nginx(
                    &self.site_runtime,
                    &install_root,
                    &state,
                ),
            ),
        };
        match result {
            Ok(warnings) => {
                self.log_info(&format!("{title}：{done}"));
                self.data = load_data();
                let mut text = format!("Nginx {done}");
                if !warnings.is_empty() {
                    let warning = warnings.join("；");
                    self.log_error(&warning);
                    text.push_str(&format!("（{warning}）"));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("{title} 失败：{err}"));
                self.data = load_data();
                if err.ends_with("已被占用") {
                    self.set_message(true, err, cx);
                } else {
                    self.show_site_error(format!("{title} 失败"), err, cx);
                }
            }
        }
    }

    pub fn request_delete_site(&mut self, site_id: &str, cx: &mut Context<Self>) {
        let name = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.sites.iter().find(|site| site.id == site_id))
            .map(|site| site.name.clone());
        if let Some(name) = name {
            self.pending_site_delete = Some(DeleteSiteState {
                site_id: site_id.to_string(),
                name,
            });
            self.reset_site_modal_position();
            cx.notify();
        }
    }

    pub fn cancel_delete_site(&mut self, cx: &mut Context<Self>) {
        self.pending_site_delete = None;
        cx.notify();
    }

    pub fn confirm_delete_site(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_site_delete.take() else {
            return;
        };
        let (install_root, state) = match &self.data {
            Ok(data) => (data.install_root.clone(), data.state.clone()),
            Err(_) => return,
        };
        let store_before = match sites::load_sites(&install_root) {
            Ok(store) => store,
            Err(err) => {
                self.show_site_error("读取站点配置失败".into(), err, cx);
                return;
            }
        };
        let mut store_after = store_before.clone();
        store_after
            .sites
            .retain(|site| site.id != pending.site_id);
        match site_runtime::apply_site_change_with_runtime(
            &self.site_runtime,
            &install_root,
            &state,
            &store_before,
            store_after,
            None,
            None,
        ) {
            Ok(warnings) => {
                self.log_info(&format!("删除站点 {}", pending.name));
                self.data = load_data();
                let mut text = format!("已删除站点 {}", pending.name);
                if !warnings.is_empty() {
                    let warning = warnings.join("；");
                    self.log_error(&warning);
                    text.push_str(&format!("（{warning}）"));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("删除站点 {} 失败：{err}", pending.name));
                self.data = load_data();
                self.show_site_error(format!("删除站点 {} 失败", pending.name), err, cx);
            }
        }
    }

    fn set_message(&mut self, error: bool, text: String, cx: &mut Context<Self>) {
        self.message_seq = self.message_seq.wrapping_add(1);
        let seq = self.message_seq;
        self.message = Some(Message { error, text });

        let delay = if error {
            Duration::from_secs(8)
        } else {
            Duration::from_secs(4)
        };
        self.message_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                if this.message_seq == seq {
                    this.message = None;
                    cx.notify();
                }
            });
        }));
        cx.notify();
    }

    fn dismiss_message(&mut self, cx: &mut Context<Self>) {
        self.message = None;
        self.message_task = None;
        cx.notify();
    }

    fn log_info(&self, message: &str) {
        if let Ok(data) = &self.data {
            let _ = newenv_core::log_info(&data.install_root, message);
        }
    }

    fn log_error(&self, message: &str) {
        if let Ok(data) = &self.data {
            let _ = newenv_core::log_error(&data.install_root, message);
        }
    }

    pub fn reload_logs(&mut self, cx: &mut Context<Self>) {
        self.logs = match &self.data {
            Ok(data) => newenv_core::read_logs(&data.install_root, 300).unwrap_or_else(|err| {
                newenv_core::Logs {
                    normal: format!("读取日志失败：{err}"),
                    errors: String::new(),
                }
            }),
            Err(_) => newenv_core::Logs::default(),
        };
        cx.notify();
    }

    pub fn copy_log(&mut self, errors: bool, cx: &mut Context<Self>) {
        let text = if errors {
            &self.logs.errors
        } else {
            &self.logs.normal
        };
        if text.is_empty() {
            self.set_message(
                true,
                if errors {
                    "暂无错误日志".into()
                } else {
                    "暂无应用日志".into()
                },
                cx,
            );
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
        self.set_message(
            false,
            if errors {
                "已复制错误日志".into()
            } else {
                "已复制应用日志".into()
            },
            cx,
        );
    }

    pub fn clear_log(&mut self, errors: bool, cx: &mut Context<Self>) {
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let install_root = data.install_root.clone();
        match newenv_core::clear_log(&install_root, errors) {
            Ok(()) => {
                if errors {
                    self.logs.errors.clear();
                } else {
                    self.logs.normal.clear();
                }
                self.set_message(
                    false,
                    if errors {
                        "已清空错误日志".into()
                    } else {
                        "已清空应用日志".into()
                    },
                    cx,
                );
            }
            Err(err) => {
                self.set_message(true, format!("清空日志失败：{err}"), cx);
            }
        }
    }

    pub fn add_path(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let bin_dir = data.bin_dir.clone();
        match newenv_core::add_path_entry(&bin_dir) {
            Ok(true) => {
                self.log_info("PATH：已添加 NewEnv 目录");
                self.data = load_data();
                self.set_message(false, "已添加 PATH，新开终端后生效".into(), cx);
            }
            Ok(false) => self.set_message(false, "PATH 中已存在 NewEnv 目录".into(), cx),
            Err(err) => {
                self.log_error(&format!("PATH：添加失败：{err}"));
                self.set_message(true, format!("添加 PATH 失败：{err}"), cx);
            }
        }
    }

    pub fn remove_path(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let bin_dir = data.bin_dir.clone();
        match newenv_core::remove_path_entry(&bin_dir) {
            Ok(true) => {
                self.log_info("PATH：已移除 NewEnv 目录");
                self.data = load_data();
                self.set_message(false, "已移除 PATH，新开终端后生效".into(), cx);
            }
            Ok(false) => self.set_message(false, "PATH 中没有 NewEnv 目录".into(), cx),
            Err(err) => {
                self.log_error(&format!("PATH：移除失败：{err}"));
                self.set_message(true, format!("移除 PATH 失败：{err}"), cx);
            }
        }
    }

    pub fn request_clear_cache(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        if data.cache_bytes == 0 {
            self.set_message(false, "缓存已为空".into(), cx);
            return;
        }
        self.pending_cache_clear = true;
        cx.notify();
    }

    pub fn cancel_clear_cache(&mut self, cx: &mut Context<Self>) {
        self.pending_cache_clear = false;
        cx.notify();
    }

    pub fn confirm_clear_cache(&mut self, cx: &mut Context<Self>) {
        self.pending_cache_clear = false;
        self.clear_cache(cx);
    }

    pub fn clear_cache(&mut self, cx: &mut Context<Self>) {
        self.pending_cache_clear = false;
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let install_root = data.install_root.clone();
        match newenv_core::clear_cache(&install_root) {
            Ok(cleanup) => {
                let mut text = if cleanup.files == 0 {
                    "缓存已为空".to_string()
                } else {
                    format!(
                        "已清理 {}，共 {} 个文件",
                        format_bytes(cleanup.bytes),
                        cleanup.files
                    )
                };
                if cleanup.failed > 0 {
                    text.push_str(&format!(" {} 个文件未能删除", cleanup.failed));
                    self.log_error(&format!("缓存清理：{text}"));
                } else {
                    self.log_info(&format!("缓存清理：{text}"));
                }
                self.data = load_data();
                self.set_message(cleanup.failed > 0, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("缓存清理失败：{err}"));
                self.set_message(true, format!("缓存清理失败：{err}"), cx);
            }
        }
    }

    pub fn toggle_cache(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let install_root = data.install_root.clone();
        match newenv_core::Settings::toggle_cache(&install_root) {
            Ok(settings) => {
                let state = if settings.cache_enabled {
                    "已启用下载缓存"
                } else {
                    "已禁用下载缓存"
                };
                self.log_info(state);
                self.data = load_data();
                self.set_message(false, state.into(), cx);
            }
            Err(err) => {
                self.log_error(&format!("保存缓存设置失败：{err}"));
                self.set_message(true, format!("保存缓存设置失败：{err}"), cx);
            }
        }
    }

    /// Open an official download page in the system browser. No install is
    /// attempted by NewEnv itself, so the user stays in control of UAC.
    pub fn set_mirror_preset(
        &mut self,
        manager: &'static str,
        preset: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(data) = self.data.as_ref().ok() else {
            self.set_message(true, "NewEnv 尚未初始化".into(), cx);
            return;
        };
        let install_root = data.install_root.clone();
        match newenv_core::MirrorSettings::update_selection(
            &install_root,
            manager,
            preset.as_deref(),
        ) {
            Ok(_) => {
                let label = newenv_core::mirror_manager(manager)
                    .map(|item| item.label)
                    .unwrap_or(manager);
                let text = match preset.as_deref().and_then(|id| newenv_core::mirror_preset(manager, id)) {
                    Some(preset) => format!("已启用 {label} 镜像：{}", preset.label),
                    None => format!("已关闭 {label} 镜像，使用官方源"),
                };
                self.log_info(&text);
                self.data = load_data();
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("保存 {manager} 镜像设置失败：{err}"));
                self.set_message(true, format!("保存镜像设置失败：{err}"), cx);
            }
        }
    }

    pub fn open_external_url(&mut self, url: &str, cx: &mut Context<Self>) {
        self.log_info(&format!("打开外部链接：{url}"));
        cx.open_url(url);
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        self.data = load_data();
        self.reload_logs(cx);
        self.message = None;
        self.pending_uninstall = None;
        self.pending_cache_clear = false;
        cx.notify();
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        let next = if cx.theme().is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        apply_theme(next, cx);
        if let Err(err) = save_theme_mode(next) {
            self.set_message(true, format!("主题设置保存失败：{err}"), cx);
        }
    }

    fn mariadb_switch_blocked(&mut self, tab: RuntimeTab, cx: &mut Context<Self>) -> bool {
        if tab == RuntimeTab::Postgres {
            if let Ok(data) = &self.data {
                self.postgres_runtime.status(&data.database_paths(tab), &data.state);
            }
        }
        if self.mariadb_ui.busy.is_some() || self.database_runtime_for(tab).has_active_process() {
            self.set_message(true, "请先停止数据库并等待操作完成".into(), cx);
            return true;
        }
        false
    }

    fn reset_mariadb_view(&mut self) {
        if self.mariadb_ui.busy == Some(MariaDbBusy::Restarting) {
            self.mariadb_ui.busy = None;
        }
        self.mariadb_refresh_task = None;
        self.mariadb_ui.users.clear();
        self.mariadb_ui.databases.clear();
        self.mariadb_ui.pending_drop = None;
        self.mariadb_ui.owners.clear();
        self.mariadb_ui.running = false;
        self.mariadb_ui.active_tab = views::runtimes::MariaDbTab::Databases;
    }

    pub fn activate(&mut self, version: &str, variant: &str, cx: &mut Context<Self>) {
        let tab = self.tab;
        self.activate_runtime(tab, version, variant, cx);
    }

    /// Enable a downloaded runtime directly from a finished download task.
    pub fn activate_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let (runtime, version, variant) = match self.jobs.get(&id) {
            Some(job) if job.status == JobStatus::Finished => (
                job.runtime,
                job.version.clone(),
                job.variant.clone(),
            ),
            _ => return,
        };
        let Some(tab) = RuntimeTab::from_id(runtime) else {
            self.set_message(true, "不支持启用该运行时".into(), cx);
            return;
        };
        let (installed, active) = match &self.data {
            Ok(data) => {
                let installed = data.state.installed.iter().any(|entry| {
                    entry.runtime == runtime
                        && entry.version == version
                        && entry.variant == variant
                });
                let active = installed
                    && data
                        .state
                        .active
                        .get(runtime)
                        .is_some_and(|key| key.version == version && key.variant == variant);
                (installed, active)
            }
            Err(_) => (false, false),
        };
        if !installed {
            self.set_message(true, "该版本已不在已安装列表中".into(), cx);
            return;
        }
        if active {
            return;
        }
        self.activate_runtime(tab, &version, &variant, cx);
    }

    pub fn activate_runtime(
        &mut self,
        tab: RuntimeTab,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        if let Some(text) = self.blocking_reason() {
            self.set_message(true, text, cx);
            return;
        }
        if tab.is_managed_db() && self.mariadb_switch_blocked(tab, cx) {
            return;
        }
        if tab == RuntimeTab::Tomcat && self.tomcat_runtime.has_active_process() {
            let same_active = self
                .data
                .as_ref()
                .ok()
                .and_then(|data| data.state.active.get("tomcat"))
                .is_some_and(|key| key.version == version && key.variant == variant);
            if !same_active {
                self.set_message(true, "请先停止 Tomcat 再切换全局版本".into(), cx);
                return;
            }
        }
        if tab == RuntimeTab::Java && self.tomcat_runtime.has_active_process() {
            let same_active = self
                .data
                .as_ref()
                .ok()
                .and_then(|data| data.state.active.get("java"))
                .is_some_and(|key| key.version == version && key.variant == variant);
            if !same_active {
                self.set_message(true, "请先停止 Tomcat 再切换全局 Java 版本".into(), cx);
                return;
            }
        }
        if tab == RuntimeTab::Maven {
            let has_java = self
                .data
                .as_ref()
                .ok()
                .is_some_and(|data| data.state.active.contains_key("java"));
            if !has_java {
                self.set_message(true, "Maven 需要先在「编程语言 → Java」启用一个 Java 版本".into(), cx);
                return;
            }
        }
        if tab == RuntimeTab::Composer {
            let has_php = self
                .data
                .as_ref()
                .ok()
                .is_some_and(|data| data.state.active.contains_key("php"));
            if !has_php {
                self.set_message(true, "Composer 需要先在「编程语言 → PHP」启用一个 PHP 版本".into(), cx);
                return;
            }
        }

        let mut nginx_switch = None;
        if tab == RuntimeTab::Nginx {
            let (install_root, state, store) = match &self.data {
                Ok(data) => match sites::load_sites(&data.install_root) {
                    Ok(store) => (data.install_root.clone(), data.state.clone(), store),
                    Err(err) => {
                        self.set_message(true, format!("读取站点配置失败：{err}"), cx);
                        return;
                    }
                },
                Err(_) => return,
            };
            let same_active = state
                .active
                .get("nginx")
                .is_some_and(|key| key.version == version && key.variant == variant);
            if !same_active {
                let mut new_state = state.clone();
                new_state.active.insert(
                    "nginx".into(),
                    newenv_core::RuntimeKey {
                        version: version.to_string(),
                        variant: variant.to_string(),
                    },
                );
                if let Err(err) = site_runtime::switch_nginx_version(
                    &self.site_runtime,
                    &install_root,
                    &state,
                    &new_state,
                    &store,
                ) {
                    self.log_error(&format!("切换 Nginx 版本到 {version} 失败：{err}"));
                    self.set_message(true, format!("切换 Nginx 版本失败：{err}"), cx);
                    return;
                }
                nginx_switch = Some((install_root, state, new_state, store));
            }
        }

        let result = match tab {
            RuntimeTab::Php => newenv_core::use_php(version, variant),
            RuntimeTab::Python => newenv_core::use_python(version, variant),
            RuntimeTab::Go => newenv_core::use_go(version, variant),
            RuntimeTab::Java => newenv_core::use_java(version, variant).map(|result| result.config),
            RuntimeTab::Nginx => newenv_core::use_nginx(version, variant),
            RuntimeTab::Tomcat => newenv_core::use_tomcat(version, variant),
            RuntimeTab::Caddy => newenv_core::use_caddy(version, variant),
            RuntimeTab::MariaDb => newenv_core::use_mariadb(version, variant),
            RuntimeTab::Postgres => newenv_core::use_postgresql(version, variant),
            RuntimeTab::Sqlite => newenv_core::use_sqlite(version, variant),
            RuntimeTab::Node => newenv_core::use_nodejs(version, variant),
            RuntimeTab::MySql => newenv_core::use_mysql(version, variant),
            RuntimeTab::LlvmMingw => newenv_core::use_llvm_mingw(version, variant),
            RuntimeTab::Maven => newenv_core::use_maven(version, variant),
            RuntimeTab::Composer => newenv_core::use_composer(version, variant),
        };

        match result {
            Ok(_) => {
                let warnings = match &self.data {
                    Ok(data) => install_task::ensure_shims(tab.id(), &data.install_root),
                    Err(_) => Vec::new(),
                };
                self.log_info(&format!("启用 {} {}", tab.label(), version));
                self.data = load_data();
                let mut text = format!("已启用 {} {}", tab.label(), version);
                if tab.is_managed_db() {
                    self.reset_mariadb_view();
                    text = MARIADB_SWITCH_NOTICE.into();
                }
                if let Some((_, _, _, ref store)) = nginx_switch {
                    if !store.sites.is_empty() {
                        text.push_str("，原站点配置已校验");
                    }
                }
                if !warnings.is_empty() {
                    self.log_error(&format!(
                        "{} shim 提示：{}",
                        tab.label(),
                        warnings.join("；")
                    ));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                if let Some((install_root, old_state, new_state, store)) = nginx_switch {
                    if sites::active_nginx_version(&old_state).is_some() {
                        let _ = site_runtime::switch_nginx_version(
                            &self.site_runtime,
                            &install_root,
                            &new_state,
                            &old_state,
                            &store,
                        );
                    }
                }
                self.log_error(&format!(
                    "启用 {} {} 失败：{err}",
                    tab.label(),
                    version
                ));
                self.set_message(true, format!("启用失败：{err}"), cx);
            }
        }
    }

    pub fn select_nginx_version(
        &mut self,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        let (install_root, state, store) = match &self.data {
            Ok(data) => match sites::load_sites(&data.install_root) {
                Ok(store) => (
                    data.install_root.clone(),
                    data.state.clone(),
                    store,
                ),
                Err(err) => {
                    self.set_message(true, format!("读取站点配置失败：{err}"), cx);
                    return;
                }
            },
            Err(_) => return,
        };
        let same_active = state
            .active
            .get("nginx")
            .is_some_and(|key| key.version == version && key.variant == variant);
        if same_active {
            return;
        }
        let mut new_state = state.clone();
        new_state.active.insert(
            "nginx".into(),
            newenv_core::RuntimeKey {
                version: version.to_string(),
                variant: variant.to_string(),
            },
        );
        if let Err(err) = site_runtime::switch_nginx_version(
            &self.site_runtime,
            &install_root,
            &state,
            &new_state,
            &store,
        ) {
            self.log_error(&format!("切换 Nginx 版本到 {version} 失败：{err}"));
            self.set_message(true, format!("切换 Nginx 版本失败：{err}"), cx);
            return;
        }
        match newenv_core::use_nginx(version, variant) {
            Ok(_) => {
                let warnings = match &self.data {
                    Ok(data) => install_task::ensure_shims("nginx", &data.install_root),
                    Err(_) => Vec::new(),
                };
                self.log_info(&format!("启用 Nginx {version}"));
                self.data = load_data();
                let mut text = format!("已启用 Nginx {version}");
                if !store.sites.is_empty() {
                    text.push_str("，原站点配置已校验");
                }
                if !warnings.is_empty() {
                    self.log_error(&format!("Nginx shim 提示：{}", warnings.join("；")));
                }
                self.set_message(false, text, cx);
            }
            Err(err) => {
                if sites::active_nginx_version(&state).is_some() {
                    let _ = site_runtime::switch_nginx_version(
                        &self.site_runtime,
                        &install_root,
                        &new_state,
                        &state,
                        &store,
                    );
                }
                self.log_error(&format!("启用 Nginx {version} 失败：{err}"));
                self.set_message(true, format!("启用 Nginx 失败：{err}"), cx);
            }
        }
    }

    pub fn select_tomcat_version(
        &mut self,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        if self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再切换版本".into(), cx);
            return;
        }
        let same_active = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.state.active.get("tomcat"))
            .is_some_and(|key| key.version == version && key.variant == variant);
        if same_active {
            return;
        }
        match newenv_core::use_tomcat(version, variant) {
            Ok(_) => {
                self.log_info(&format!("启用 Tomcat {version}"));
                self.data = load_data();
                self.set_message(false, format!("已启用 Tomcat {version}"), cx);
            }
            Err(err) => {
                self.log_error(&format!("启用 Tomcat {version} 失败：{err}"));
                self.set_message(true, format!("启用 Tomcat 失败：{err}"), cx);
            }
        }
    }

    pub fn select_mariadb_version(
        &mut self,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        if self.mariadb_switch_blocked(self.tab, cx) {
            return;
        }
        let same_active = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.state.active.get(self.tab.id()))
            .is_some_and(|key| key.version == version && key.variant == variant);
        if same_active {
            return;
        }
        let result = if self.tab == RuntimeTab::Postgres {
            newenv_core::use_postgresql(version, variant)
        } else if self.tab == RuntimeTab::MySql {
            newenv_core::use_mysql(version, variant)
        } else {
            newenv_core::use_mariadb(version, variant)
        };
        match result {
            Ok(_) => {
                self.log_info(&format!("启用数据库版本 {version}"));
                self.data = load_data();
                self.reset_mariadb_view();
                self.set_message(false, MARIADB_SWITCH_NOTICE.into(), cx);
            }
            Err(err) => {
                self.log_error(&format!("启用数据库版本 {version} 失败：{err}"));
                self.set_message(true, format!("启用数据库版本失败：{err}"), cx);
            }
        }
    }

    pub fn select_tomcat_java(
        &mut self,
        version: &str,
        variant: &str,
        cx: &mut Context<Self>,
    ) {
        if self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再切换 Java 版本".into(), cx);
            return;
        }
        let same_active = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.state.active.get("java"))
            .is_some_and(|key| key.version == version && key.variant == variant);
        if same_active {
            return;
        }
        match newenv_core::use_java(version, variant) {
            Ok(_) => {
                let warnings = match &self.data {
                    Ok(data) => install_task::ensure_shims("java", &data.install_root),
                    Err(_) => Vec::new(),
                };
                self.log_info(&format!("启用 Java {version}（Tomcat 将使用该版本）"));
                self.data = load_data();
                if !warnings.is_empty() {
                    self.log_error(&format!("Java shim 提示：{}", warnings.join("；")));
                }
                self.set_message(
                    false,
                    format!("已启用 Java {version}（Tomcat 将使用该版本）"),
                    cx,
                );
            }
            Err(err) => {
                self.log_error(&format!("启用 Java {version} 失败：{err}"));
                self.set_message(true, format!("启用 Java 失败：{err}"), cx);
            }
        }
    }

    pub fn deactivate(&mut self, version: &str, variant: &str, cx: &mut Context<Self>) {
        let runtime = self.tab.id();
        let label = self.tab.label();
        if self.tab == RuntimeTab::Nginx {
            if let Ok(data) = &self.data {
                if !data.sites.is_empty() {
                    self.set_message(
                        true,
                        "仍有站点使用全局 Nginx 版本，请先删除站点或启用其他 Nginx 版本".into(),
                        cx,
                    );
                    return;
                }
            }
        }
        if self.tab.is_managed_db() && self.mariadb_switch_blocked(self.tab, cx) {
            return;
        }
        if self.tab == RuntimeTab::Tomcat && self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再停用该版本".into(), cx);
            return;
        }
        if self.tab == RuntimeTab::Java && self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再停用 Java 版本".into(), cx);
            return;
        }

        // Confirm the row still points at the active version before doing
        // anything, so a stale click cannot stop a different version.
        let matches_active = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.state.active.get(runtime))
            .map(|key| key.version == version && key.variant == variant)
            .unwrap_or(false);
        if !matches_active {
            self.set_message(true, "该版本未处于启用状态".into(), cx);
            return;
        }

        match newenv_core::deactivate_runtime(runtime) {
            Ok(_) => {
                self.log_info(&format!("停用 {label} {version}"));
                self.data = load_data();
                let has_shims = newenv_core::runtime_capabilities(runtime)
                    .is_some_and(|capabilities| !capabilities.shim_names.is_empty());
                let text = if has_shims {
                    format!("已停用 {label}，命令仍保留并会提示未启用")
                } else {
                    format!("已停用 {label}")
                };
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("停用 {label} {version} 失败：{err}"));
                self.set_message(true, format!("停用失败：{err}"), cx);
            }
        }
    }

    pub fn start_install(&mut self, version: &str, variant: &str, cx: &mut Context<Self>) {
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        let runtime = self.tab.id();

        if let Ok(data) = &self.data {
            if data
                .state
                .installed
                .iter()
                .any(|entry| entry.runtime == runtime && entry.version == version)
            {
                return;
            }
        }
        if self.jobs.values().any(|job| {
            job.runtime == runtime
                && job.version == version
                && matches!(job.status, JobStatus::Running | JobStatus::Paused)
        }) {
            self.set_message(true, "该版本已在下载列表中".into(), cx);
            return;
        }

        let id = self.next_job_id;
        self.next_job_id = self.next_job_id.wrapping_add(1);
        let cancel = new_cancel_flag();
        clear_pending_cleanup_for_artifact(&install_root, runtime, version, variant);
        self.log_info(&format!(
            "开始下载 {} {}（任务 #{id}）",
            self.tab.label(),
            version
        ));

        self.jobs.insert(
            id,
            InstallJob {
                id,
                runtime,
                version: version.to_string(),
                variant: variant.to_string(),
                downloaded: 0,
                total: None,
                speed: 0,
                peak_speed: 0,
                phase: "准备下载".into(),
                source: "探测中".into(),
                source_url: String::new(),
                status: JobStatus::Running,
                cancel: cancel.clone(),
                started_at: Some(newenv_core::unix_now_seconds()),
                finished_at: None,
                duration_ms: 0,
                active_since: Some(Instant::now()),
            },
        );
        self.persist_jobs(true);
        self.spawn_job_worker(
            id,
            runtime,
            version.to_string(),
            variant.to_string(),
            install_root,
            cancel,
            cx,
        );
        self.set_message(false, format!("已加入下载队列：{} {version}", self.tab.label()), cx);
    }

    #[allow(clippy::too_many_arguments)]
    fn spawn_job_worker(
        &mut self,
        id: u64,
        runtime: &'static str,
        version: String,
        variant: String,
        install_root: std::path::PathBuf,
        cancel: install_task::CancelFlag,
        cx: &mut Context<Self>,
    ) {
        let (tx, rx) = async_channel::unbounded();
        install_task::spawn(
            id,
            runtime,
            version,
            variant,
            install_root,
            cancel,
            tx,
        );
        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let finished = matches!(&event, InstallEvent::Finished { .. });
                let updated = this.update(cx, |this, cx| {
                    this.handle_install_event(event, cx);
                });
                if updated.is_err() || finished {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if let Some(job) = this.jobs.get_mut(&id) {
                    if job.status == JobStatus::Running {
                        finish_job_clock(job);
                        job.status = JobStatus::Failed;
                        job.phase = "任务意外结束".into();
                        this.log_error(&format!("下载任务 #{id} 意外结束"));
                    }
                }
                this.persist_jobs(true);
                cx.notify();
            });
        });
        self.install_tasks.insert(id, task);
    }

    pub fn retry_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.get(&id) else {
            return;
        };
        if job.status != JobStatus::Failed {
            return;
        }
        let runtime = job.runtime;
        let version = job.version.clone();
        let variant = job.variant.clone();
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        if let Ok(data) = &self.data {
            if data
                .state
                .installed
                .iter()
                .any(|entry| entry.runtime == runtime && entry.version == version)
            {
                self.set_message(true, "该版本已安装，无需重试".into(), cx);
                return;
            }
        }
        if self.jobs.values().any(|other| {
            other.id != id
                && other.runtime == runtime
                && other.version == version
                && matches!(other.status, JobStatus::Running | JobStatus::Paused)
        }) {
            self.set_message(true, "该版本已在下载列表中".into(), cx);
            return;
        }
        let cancel = new_cancel_flag();
        clear_pending_cleanup_for_artifact(&install_root, runtime, &version, &variant);
        if let Some(job) = self.jobs.get_mut(&id) {
            job.cancel = cancel.clone();
            job.status = JobStatus::Running;
            job.phase = "准备重试".into();
            job.downloaded = 0;
            job.total = None;
            job.speed = 0;
            job.peak_speed = 0;
            job.source = "探测中".into();
            job.source_url.clear();
            job.started_at = Some(newenv_core::unix_now_seconds());
            job.finished_at = None;
            job.duration_ms = 0;
            job.active_since = Some(Instant::now());
        }
        self.persist_jobs(true);
        self.spawn_job_worker(
            id,
            runtime,
            version.clone(),
            variant,
            install_root,
            cancel,
            cx,
        );
        let label = RuntimeTab::from_id(runtime)
            .map(RuntimeTab::label)
            .unwrap_or("运行时");
        self.log_info(&format!("重试下载 {label} {version}（任务 #{id}）"));
        self.set_message(false, format!("已重新开始：{label} {version}"), cx);
    }

    pub fn request_uninstall(
        &mut self,
        version: &str,
        variant: &str,
        active: bool,
        cx: &mut Context<Self>,
    ) {
        if self.tab.is_managed_db() && self.mariadb_switch_blocked(self.tab, cx) {
            return;
        }
        if self.tab == RuntimeTab::Tomcat && self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再删除版本".into(), cx);
            return;
        }
        if self.tab == RuntimeTab::Java && self.tomcat_runtime.has_active_process() {
            self.set_message(true, "请先停止 Tomcat 再删除 Java 版本".into(), cx);
            return;
        }
        self.message = None;
        self.message_task = None;
        self.pending_uninstall = Some(PendingUninstall {
            runtime: self.tab.id(),
            version: version.to_string(),
            variant: variant.to_string(),
            active,
        });
        cx.notify();
    }

    pub fn cancel_uninstall(&mut self, cx: &mut Context<Self>) {
        self.pending_uninstall = None;
        cx.notify();
    }

    pub fn confirm_uninstall(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.pending_uninstall.take() else {
            return;
        };
        if self.removing.is_some() {
            return;
        }

        let (tx, rx) = async_channel::unbounded();
        self.removing = Some(RemoveJob {
            version: pending.version.clone(),
        });
        install_task::spawn_uninstall(
            pending.runtime,
            pending.version,
            pending.variant,
            pending.active,
            tx,
        );

        let task = cx.spawn(async move |this, cx| {
            while let Ok(event) = rx.recv().await {
                let finished = matches!(event, UninstallEvent::Finished(_));
                let updated = this.update(cx, |this, cx| {
                    this.handle_uninstall_event(event, cx);
                });
                if updated.is_err() || finished {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                if this.removing.is_some() {
                    this.removing = None;
                    this.set_message(true, "删除任务意外结束，请重试".into(), cx);
                }
            });
        });
        self.uninstall_task = Some(task);
        cx.notify();
    }

    fn handle_uninstall_event(&mut self, event: UninstallEvent, cx: &mut Context<Self>) {
        let UninstallEvent::Finished(result) = event;
        self.removing = None;
        self.uninstall_task = None;
        match result {
            Ok(outcome) => {
                self.data = load_data();
                let label = RuntimeTab::from_id(outcome.runtime)
                    .map(RuntimeTab::label)
                    .unwrap_or("运行时");
                let mut text = format!("已删除 {label} {}", outcome.version);
                if outcome.was_active {
                    text.push_str("，已停用");
                }
                if let Some(change) = &outcome.java_home {
                    if change.restored {
                        if change.previous.is_some() {
                            text.push_str("，JAVA_HOME 已恢复");
                        } else {
                            text.push_str("，JAVA_HOME 已清除");
                        }
                    } else if change.left_unchanged {
                        text.push_str("，JAVA_HOME 未改动（已被外部修改）");
                    }
                }
                if let Some(warning) = outcome.warning {
                    text.push_str(&format!("；{warning}"));
                }
                self.log_info(&format!("删除 {label} {}", outcome.version));
                self.set_message(false, text, cx);
            }
            Err(err) => {
                self.log_error(&format!("删除失败：{err}"));
                self.set_message(true, format!("删除失败：{err}"), cx);
            }
        }
        cx.notify();
    }

    fn blocking_reason(&self) -> Option<String> {
        if self.removing.is_some() {
            return Some("正在删除，请稍候".into());
        }
        if self.pending_uninstall.is_some() {
            return Some("请先确认或取消删除".into());
        }
        None
    }

    fn handle_install_event(&mut self, event: InstallEvent, cx: &mut Context<Self>) {
        match event {
            InstallEvent::Source { id, label, url } => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.source = label;
                    job.source_url = url;
                }
                self.persist_jobs(true);
            }
            InstallEvent::Download {
                id,
                downloaded,
                total,
                speed,
            } => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    job.downloaded = downloaded;
                    job.total = total;
                    if job.status == JobStatus::Running && !job.source_url.is_empty() {
                        job.peak_speed = job.peak_speed.max(speed);
                    }
                    job.speed = speed;
                    job.phase = "正在下载".into();
                }
                self.persist_jobs(false);
            }
            InstallEvent::Phase { id, phase } => {
                if let Some(job) = self.jobs.get_mut(&id) {
                    if phase.contains("extracting") || phase.contains("verifying") {
                        job.downloaded = 0;
                        job.total = None;
                        job.speed = 0;
                    }
                    job.phase = phase;
                }
                self.persist_jobs(true);
            }
            InstallEvent::Finished { id, result, cancel } => {
                // A paused job can be resumed before its worker notices the
                // cancel flag, which starts a second worker for the same id.
                // Only the run whose flag is still attached to the job may
                // settle it; otherwise the stale worker would mark the fresh
                // download as paused.
                let superseded = self
                    .jobs
                    .get(&id)
                    .map(|job| !std::sync::Arc::ptr_eq(&job.cancel, &cancel))
                    .unwrap_or(true);
                if superseded {
                    return;
                }
                let cancelled = self
                    .jobs
                    .get(&id)
                    .map(|job| job.cancel.load(Ordering::Relaxed))
                    .unwrap_or(false);
                match result {
                    Ok(outcome) => {
                        self.data = load_data();
                        let label = RuntimeTab::from_id(outcome.runtime)
                            .map(RuntimeTab::label)
                            .unwrap_or("运行时");
                        if !outcome.warnings.is_empty() {
                            self.log_error(&format!(
                                "{label} shim 提示：{}",
                                outcome.warnings.join("；")
                            ));
                        }
                        let log_source = newenv_core::format_source_label(
                            &outcome.source_label,
                            &outcome.source_url,
                            Some(label),
                        );
                        self.log_info(&format!("下载完成 {label} {}", outcome.version));
                        self.log_info(&log_source);
                        if let Some(job) = self.jobs.get_mut(&id) {
                            finish_job_clock(job);
                            job.status = JobStatus::Finished;
                            job.phase = "已完成".into();
                            job.downloaded = 0;
                            job.total = None;
                            job.speed = 0;
                            job.source = outcome.source_label;
                            job.source_url = outcome.source_url;
                        }
                        self.set_message(false, format!("已安装 {label} {}", outcome.version), cx);
                    }
                    Err(err) => {
                        if cancelled {
                            // The user already saw the pause; just settle the
                            // job so a later resume starts from a clean state.
                            if let Some(job) = self.jobs.get_mut(&id) {
                                accumulate_active_time(job);
                                job.status = JobStatus::Paused;
                                job.phase = "已暂停".into();
                                job.speed = 0;
                                job.finished_at = None;
                            }
                            self.log_info(&format!("下载任务 #{id} 已暂停"));
                        } else {
                            self.log_error(&format!("下载失败：{err}"));
                            self.set_message(true, format!("下载失败：{err}"), cx);
                            if let Some(job) = self.jobs.get_mut(&id) {
                                finish_job_clock(job);
                                job.status = JobStatus::Failed;
                                job.phase = "失败".into();
                                job.speed = 0;
                            }
                        }
                    }
                }
                self.persist_jobs(true);
            }
        }
        cx.notify();
    }

    pub fn pause_job(&mut self, id: u64, cx: &mut Context<Self>) {
        if let Some(job) = self.jobs.get_mut(&id) {
            if job.status == JobStatus::Running {
                job.cancel.store(true, Ordering::Relaxed);
                // Reflect the pause immediately. The worker only notices the
                // flag on its next loop iteration, which can be blocked inside
                // a socket read for seconds; waiting for that makes the button
                // feel unresponsive. The worker still finishes its own cleanup
                // and emits the terminal event.
                accumulate_active_time(job);
                job.status = JobStatus::Paused;
                job.phase = "已暂停".into();
                job.speed = 0;
                job.finished_at = None;
                self.log_info(&format!("暂停下载任务 #{id}"));
            }
        }
        self.persist_jobs(true);
        cx.notify();
    }

    pub fn resume_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(job) = self.jobs.get(&id) else {
            return;
        };
        if job.status != JobStatus::Paused {
            return;
        }
        let runtime = job.runtime;
        let version = job.version.clone();
        let variant = job.variant.clone();
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        let cancel = new_cancel_flag();
        if let Some(job) = self.jobs.get_mut(&id) {
            job.cancel = cancel.clone();
            job.status = JobStatus::Running;
            job.phase = "准备继续".into();
            job.speed = 0;
            job.source.clear();
            job.source_url.clear();
            job.finished_at = None;
            job.active_since = Some(Instant::now());
        }
        self.persist_jobs(true);
        self.spawn_job_worker(
            id,
            runtime,
            version,
            variant,
            install_root,
            cancel,
            cx,
        );
        self.log_info(&format!("继续下载任务 #{id}"));
        cx.notify();
    }

    pub fn remove_job(&mut self, id: u64, cx: &mut Context<Self>) {
        let description = self.jobs.get(&id).map(|job| {
            let label = RuntimeTab::from_id(job.runtime)
                .map(RuntimeTab::label)
                .unwrap_or("运行时");
            format!("删除下载任务 #{id}：{label} {}", job.version)
        });
        let meta = self.jobs.get(&id).map(|job| {
            (
                job.runtime,
                job.version.clone(),
                job.variant.clone(),
                matches!(job.status, JobStatus::Running | JobStatus::Paused),
            )
        });
        if let Some(job) = self.jobs.get_mut(&id) {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.jobs.remove(&id);
        self.install_tasks.remove(&id);
        self.persist_jobs(true);
        if let Some((runtime, version, variant, active)) = meta {
            if let Ok(data) = &self.data {
                let install_root = data.install_root.clone();
                if let Some(stem) =
                    cleanup_deleted_partial(&install_root, runtime, &version, &variant, active)
                {
                    if let Ok(data) = self.data.as_mut() {
                        data.downloads.records.retain(|record| record.file_name != stem);
                    }
                }
            }
        }
        if let Some(description) = description {
            self.log_info(&description);
        }
        cx.notify();
    }

    /// Continue a partial download left over from a previous session by
    /// starting a fresh install for the same version; the core resumes from
    /// the existing `.part` file.
    pub fn resume_partial(&mut self, file_name: &str, cx: &mut Context<Self>) {
        let Some(record) = self
            .data
            .as_ref()
            .ok()
            .and_then(|data| data.downloads.records.iter().find(|r| r.file_name == file_name))
            .cloned()
        else {
            return;
        };
        let (Some(runtime_id), Some(version), Some(variant)) =
            (record.runtime, record.version, record.variant)
        else {
            self.set_message(
                true,
                "该文件已不在版本清单中，无法继续下载".into(),
                cx,
            );
            return;
        };
        let Some(runtime) = RuntimeTab::from_id(&runtime_id) else {
            return;
        };
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        if self.jobs.values().any(|job| {
            job.runtime == runtime.id()
                && job.version == version
                && matches!(job.status, JobStatus::Running | JobStatus::Paused)
        }) {
            self.set_message(true, "该版本已在下载列表中".into(), cx);
            return;
        }

        let id = self.next_job_id;
        self.next_job_id = self.next_job_id.wrapping_add(1);
        let cancel = new_cancel_flag();
        clear_pending_cleanup_for_artifact(&install_root, runtime.id(), &version, &variant);
        self.jobs.insert(
            id,
            InstallJob {
                id,
                runtime: runtime.id(),
                version: version.clone(),
                variant: variant.clone(),
                downloaded: record.downloaded,
                total: record.total,
                speed: 0,
                peak_speed: 0,
                phase: "准备继续".into(),
                source: "探测中".into(),
                source_url: String::new(),
                status: JobStatus::Running,
                cancel: cancel.clone(),
                started_at: Some(newenv_core::unix_now_seconds()),
                finished_at: None,
                duration_ms: 0,
                active_since: Some(Instant::now()),
            },
        );
        self.persist_jobs(true);
        self.log_info(&format!(
            "继续下载 {} {}（任务 #{id}）",
            runtime.label(),
            version
        ));
        self.spawn_job_worker(
            id,
            runtime.id(),
            version,
            variant,
            install_root,
            cancel,
            cx,
        );
        cx.notify();
    }

    /// Drop a partial download: delete the `.part` file and refresh the
    /// snapshot so the row disappears immediately.
    pub fn discard_partial(&mut self, file_name: &str, cx: &mut Context<Self>) {
        let install_root = match &self.data {
            Ok(data) => data.install_root.clone(),
            Err(_) => return,
        };
        let path = newenv_core::downloads::downloads_dir(&install_root)
            .join(format!("{file_name}.part"));
        if let Err(err) = std::fs::remove_file(&path) {
            if err.kind() != std::io::ErrorKind::NotFound {
                self.set_message(true, format!("删除失败：{err}"), cx);
                return;
            }
        }
        remove_pending_cleanup_name(&install_root, file_name);
        if let Ok(data) = self.data.as_mut() {
            data.downloads = newenv_core::refresh_snapshot(&install_root).unwrap_or_default();
        }
        self.set_message(false, "已删除该下载文件".into(), cx);
        cx.notify();
    }

    pub fn request_clear_jobs(&mut self, cx: &mut Context<Self>) {
        let has_unfinished = self
            .jobs
            .values()
            .any(|job| matches!(job.status, JobStatus::Running | JobStatus::Paused));
        if has_unfinished {
            self.pending_clear_jobs = true;
        } else {
            self.clear_jobs(cx);
        }
        cx.notify();
    }

    pub fn cancel_clear_jobs(&mut self, cx: &mut Context<Self>) {
        self.pending_clear_jobs = false;
        cx.notify();
    }

    pub fn confirm_clear_jobs(&mut self, cx: &mut Context<Self>) {
        for job in self.jobs.values_mut() {
            if job.status == JobStatus::Running {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        self.clear_jobs(cx);
        self.log_info("已清空下载记录");
        self.set_message(false, "已清空下载记录".into(), cx);
    }

    fn clear_jobs(&mut self, cx: &mut Context<Self>) {
        let metas = self
            .jobs
            .values()
            .map(|job| {
                (
                    job.runtime,
                    job.version.clone(),
                    job.variant.clone(),
                    matches!(job.status, JobStatus::Running | JobStatus::Paused),
                )
            })
            .collect::<Vec<_>>();
        for job in self.jobs.values() {
            job.cancel.store(true, Ordering::Relaxed);
        }
        self.jobs.clear();
        self.install_tasks.clear();
        self.pending_clear_jobs = false;
        self.persist_jobs(true);
        if let Ok(data) = &self.data {
            let install_root = data.install_root.clone();
            let mut stems = Vec::new();
            for (runtime, version, variant, active) in metas {
                if let Some(stem) =
                    cleanup_deleted_partial(&install_root, runtime, &version, &variant, active)
                {
                    stems.push(stem);
                }
            }
            if !stems.is_empty() {
                if let Ok(data) = self.data.as_mut() {
                    data.downloads
                        .records
                        .retain(|record| !stems.contains(&record.file_name));
                }
            }
        }
        cx.notify();
    }

    fn title_bar(&self, palette: Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let (theme_icon, theme_tooltip) = if cx.theme().is_dark() {
            (IconName::Sun, "切换到浅色模式")
        } else {
            (IconName::Moon, "切换到深色模式")
        };

        TitleBar::new()
            .bg(palette.background)
            .border_color(palette.border)
            .child(
                div()
                    .w(px(198.0))
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        img("newenv.png")
                            .w(px(20.0))
                            .h(px(20.0))
                            .object_fit(ObjectFit::Contain)
                            .flex_shrink_0(),
                    )
                    .child(div().text_sm().child("NewEnv"))
                    .child(
                        div()
                            .text_sm()
                            .text_color(palette.muted)
                            .child("本地运行时管理"),
                    ),
            )
            .child(
                // The button lives inside `TitleBar`'s drag area. `occlude`
                // keeps the bar's window-control hitbox out of the hit test
                // here; otherwise Windows reports HTCAPTION and eats the click
                // in the window-move loop instead of letting the button fire.
                div()
                    .pr_2()
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        // If the native hit test still reports HTCAPTION (for
                        // example before the first mouse move refreshes the
                        // hitboxes), consuming the bubble-phase press on the
                        // control stops DefWindowProc from entering the move
                        // loop. The button's own handler has already run and
                        // prevented the default.
                        if window.default_prevented() {
                            cx.stop_propagation();
                        }
                    })
                    .child(
                        Button::new("theme-toggle")
                            .ghost()
                            .compact()
                            .icon(theme_icon)
                            .tooltip(theme_tooltip)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_theme(cx))),
                    ),
            )
    }

    fn sidebar(&self, cx: &mut Context<Self>, _palette: Palette) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .w(px(210.0))
            .flex_shrink_0()
            .h_full()
            .p_3()
            .gap_1()
            .child(
                div().w_full().child(
                    (if self.page == Page::Home {
                        Button::new("home").primary()
                    } else {
                        Button::new("home").ghost()
                    })
                    .w_full()
                    .label("概览")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Home;
                        this.message = None;
                        this.pending_uninstall = None;
                        cx.notify();
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Runtime {
                        Button::new("runtime").primary()
                    } else {
                        Button::new("runtime").ghost()
                    })
                    .w_full()
                    .label(RuntimeCategory::All.label())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Runtime;
                        this.tab = RuntimeCategory::All.first();
                        this.refresh(cx);
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Website {
                        Button::new("website").primary()
                    } else {
                        Button::new("website").ghost()
                    })
                    .w_full()
                    .label(RuntimeCategory::Websites.label())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Website;
                        this.tab = RuntimeCategory::Websites.first();
                        this.refresh(cx);
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Database {
                        Button::new("database").primary()
                    } else {
                        Button::new("database").ghost()
                    })
                    .w_full()
                    .label(RuntimeCategory::Databases.label())
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Database;
                        this.select_runtime(RuntimeCategory::Databases.first(), cx);
                        this.refresh(cx);
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Downloads {
                        Button::new("downloads").primary()
                    } else {
                        Button::new("downloads").ghost()
                    })
                    .w_full()
                    .label({
                        let active = self
                            .jobs
                            .values()
                            .filter(|job| {
                                matches!(job.status, JobStatus::Running | JobStatus::Paused)
                            })
                            .count();
                        if active > 0 {
                            format!("下载管理 ({active})")
                        } else {
                            "下载管理".into()
                        }
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Downloads;
                        this.message = None;
                        this.pending_uninstall = None;
                        cx.notify();
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Logs {
                        Button::new("logs").primary()
                    } else {
                        Button::new("logs").ghost()
                    })
                    .w_full()
                    .label("日志")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Logs;
                        this.message = None;
                        this.pending_uninstall = None;
                        this.reload_logs(cx);
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::Settings {
                        Button::new("settings").primary()
                    } else {
                        Button::new("settings").ghost()
                    })
                    .w_full()
                    .label("设置")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::Settings;
                        this.refresh(cx);
                    })),
                ),
            )
            .child(
                div().w_full().child(
                    (if self.page == Page::About {
                        Button::new("about").primary()
                    } else {
                        Button::new("about").ghost()
                    })
                    .w_full()
                    .label("关于")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.page = Page::About;
                        this.message = None;
                        this.pending_uninstall = None;
                        cx.notify();
                    })),
                ),
            )
            .child(div().flex_1())
    }

    fn toast(&self, cx: &mut Context<Self>, palette: Palette) -> Option<AnyElement> {
        let message = self.message.as_ref()?;
        let (color, icon): (Hsla, IconName) = if message.error {
            (palette.danger, IconName::CircleX)
        } else {
            (palette.success, IconName::CircleCheck)
        };
        Some(
            div()
                .id("message-toast")
                .absolute()
                .right(px(24.0))
                .bottom(px(24.0))
                .max_w(px(440.0))
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(color)
                .bg(palette.background)
                .shadow_lg()
                .flex()
                .flex_row()
                .items_start()
                .gap_2()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| this.dismiss_message(cx)))
                .child(Icon::new(icon).text_color(color).size(px(18.0)))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .whitespace_normal()
                        .text_sm()
                        .text_color(palette.foreground)
                        .child(message.text.clone()),
                )
                .into_any_element(),
        )
    }

    fn content(&self, cx: &mut Context<Self>, palette: Palette) -> AnyElement {
        if self.loading {
            return div()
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
                        .items_center()
                        .gap_2()
                        .child(div().text_xl().child("正在初始化 NewEnv"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(palette.muted)
                                .child("正在准备安装目录和运行环境…"),
                        ),
                )
                .into_any_element();
        }
        let pending = self
            .pending_uninstall
            .as_ref()
            .map(|pending| (pending.version.as_str(), pending.variant.as_str()));
        // One entry per active job on this runtime page. Rows look up their own
        // version, so concurrent downloads no longer grey out sibling versions.
        let mut installs = self
            .jobs
            .values()
            .filter(|job| {
                job.runtime == self.tab.id()
                    && matches!(job.status, JobStatus::Running | JobStatus::Paused)
            })
            .map(|job| views::runtimes::InstallProgress {
                version: job.version.as_str(),
                downloaded: job.downloaded,
                total: job.total,
                phase: job.phase.as_str(),
                paused: job.status == JobStatus::Paused,
            })
            .collect::<Vec<_>>();
        if let Some(job) = &self.removing {
            installs.push(views::runtimes::InstallProgress {
                version: job.version.as_str(),
                downloaded: 0,
                total: None,
                phase: "正在删除",
                paused: false,
            });
        }
        let downloads_active = self
            .jobs
            .values()
            .filter(|job| matches!(job.status, JobStatus::Running | JobStatus::Paused))
            .count();
        let body = match self.page {
            Page::Home => views::home::content(
                &self.metrics,
                self.data.as_ref().ok(),
                self.jobs.len(),
                downloads_active,
                palette,
                cx,
            )
            .into_any_element(),
            Page::Downloads => views::downloads::content(
                self.jobs.values().collect::<Vec<_>>().as_slice(),
                self.data
                    .as_ref()
                    .map(|data| data.downloads.records.as_slice())
                    .unwrap_or(&[]),
                self.data.as_ref().ok(),
                self.pending_clear_jobs,
                palette,
                cx,
            )
            .into_any_element(),
            Page::Logs => views::logs::content(
                &self.logs,
                &self.log_search,
                self.logs_newest_first,
                palette,
                cx,
            )
            .into_any_element(),
            Page::Settings => match &self.data {
                Ok(data) => views::settings::content(data, palette, cx).into_any_element(),
                Err(message) => views::not_initialized(message, palette).into_any_element(),
            },
            Page::About => match &self.data {
                Ok(data) => views::about::content(data, palette, cx).into_any_element(),
                Err(message) => views::not_initialized(message, palette).into_any_element(),
            },
            Page::Runtime | Page::Database | Page::Website => match &self.data {
                Ok(data) => {
                    let category = self.page.category().unwrap_or(RuntimeCategory::All);
                    let sites_view = (self.page == Page::Website && self.tab == RuntimeTab::Nginx)
                        .then(|| NginxSitesView {
                            runtime: &self.site_runtime,
                        });
                    let tomcat_runtime = (self.page == Page::Website
                        && self.tab == RuntimeTab::Tomcat)
                        .then_some(&self.tomcat_runtime);
                    let mariadb_runtime = (self.page == Page::Database
                        && self.tab.is_managed_db())
                        .then_some(self.database_runtime());
                    let mariadb_ui = (self.page == Page::Database
                        && self.tab.is_managed_db())
                        .then_some(&self.mariadb_ui);
                    views::runtimes::content(
                        category,
                        self.tab,
                        data,
                        palette,
                        &installs,
                        pending,
                        sites_view.as_ref(),
                        tomcat_runtime,
                        mariadb_runtime,
                        mariadb_ui,
                        (self.page == Page::Website && self.tab == RuntimeTab::Caddy)
                            .then_some(&self.caddy_runtime),
                        cx,
                    )
                    .into_any_element()
                }
                Err(message) => views::not_initialized(message, palette).into_any_element(),
            },
        };

        let mut column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.0))
            .min_h_0()
            .h_full()
            .relative()
            .overflow_hidden();
        column = column.child(body);
        if let Some(toast) = self.toast(cx, palette) {
            column = column.child(toast);
        }
        column.into_any_element()
    }

    fn modal_layer(&self, palette: Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(modal) = self.exit_confirm_modal(palette, cx) {
            return Some(modal);
        }
        if let Some(modal) = self.cache_clear_modal(palette, cx) {
            return Some(modal);
        }
        if let Some(form) = self.mariadb_user_form.as_ref() {
            return Some(views::runtimes::mariadb_user_form_modal(
                self.tab == RuntimeTab::Postgres,
                form,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        if let Some(form) = self.mariadb_db_form.as_ref() {
            return Some(views::runtimes::mariadb_db_form_modal(
                self.tab == RuntimeTab::Postgres,
                form,
                &self.mariadb_ui.users,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        if let Some(form) = self.site_form.as_ref() {
            if let Ok(data) = &self.data {
                return Some(views::nginx_sites::form_modal(
                    form,
                    data,
                    palette,
                    self.site_modal_offset,
                    cx,
                ));
            }
        }
        if let Some(error) = self.site_error.as_ref() {
            return Some(views::nginx_sites::error_modal(
                error,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        if let Some(pending) = self.pending_site_delete.as_ref() {
            return Some(views::nginx_sites::delete_modal(
                pending,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        if let Some(form) = self.caddy_form.as_ref() {
            return Some(views::caddy_sites::form_modal(
                form,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        if let Some(pending) = self.caddy_delete.as_ref() {
            return Some(views::caddy_sites::delete_modal(
                pending,
                palette,
                self.site_modal_offset,
                cx,
            ));
        }
        None
    }

    fn cache_clear_modal(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.pending_cache_clear {
            return None;
        }
        let size = self
            .data
            .as_ref()
            .map(|data| format_bytes(data.cache_bytes))
            .unwrap_or_else(|_| "—".to_string());
        let dialog = views::modal_dialog(palette, 460.0, (0.0, 0.0))
            .child(div().text_lg().child("清理缓存"))
            .child(div().text_sm().child(format!(
                "当前缓存占用 {size}。确定清理吗？将删除 cache/downloads 与 cache/tmp 中的全部文件（包括未完成的部分下载），且无法恢复。"
            )))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("cache-clear-cancel")
                            .compact()
                            .secondary()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_clear_cache(cx))),
                    )
                    .child(
                        Button::new("cache-clear-confirm")
                            .compact()
                            .danger()
                            .label("确认清理")
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_clear_cache(cx))),
                    ),
            );
        Some(views::modal_backdrop(palette, dialog).into_any_element())
    }

    fn exit_confirm_modal(
        &self,
        palette: Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pending = self.pending_exit.as_ref()?;
        let services = pending.services.join("、");
        let dialog = views::modal_dialog(palette, 480.0, (0.0, 0.0))
            .child(div().text_lg().child("退出 NewEnv"))
            .child(
                div()
                    .text_sm()
                    .child(format!("以下服务正在运行：{services}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(palette.muted)
                    .child("退出 NewEnv 会将正在运行的服务一同关闭"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("exit-cancel")
                            .compact()
                            .secondary()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_exit(cx))),
                    )
                    .child(
                        Button::new("exit-confirm")
                            .compact()
                            .primary()
                            .label("确定并退出")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.confirm_exit(window, cx)
                            })),
                    ),
            );
        Some(views::modal_backdrop(palette, dialog).into_any_element())
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let modal_open = self.pending_exit.is_some()
            || self.site_error.is_some()
            || self.pending_site_delete.is_some()
            || self.site_form.is_some()
            || self.mariadb_user_form.is_some()
            || self.mariadb_db_form.is_some()
            || self.pending_cache_clear;
        if modal_open != self.modal_focus_active {
            self.modal_focus_active = modal_open;
            if modal_open {
                let focus_handle = self.focus_handle.clone();
                window.defer(cx, move |window, cx| {
                    window.focus(&focus_handle, cx);
                });
            }
        }
        let dark = cx.theme().is_dark();
        let palette = Palette {
            background: cx.theme().background,
            surface: if dark {
                rgb(0x262626).into()
            } else {
                rgb(0xffffff).into()
            },
            scrim: gpui_kit::hsla(0.0, 0.0, 0.0, 0.45),
            foreground: cx.theme().foreground,
            border: cx.theme().border,
            muted: cx.theme().muted_foreground,
            accent: cx.theme().accent,
            success: if dark {
                rgb(0x22c55e).into()
            } else {
                rgb(0x15803d).into()
            },
            info: if dark {
                rgb(0x3b82f6).into()
            } else {
                rgb(0x2563eb).into()
            },
            warning: if dark {
                rgb(0xeab308).into()
            } else {
                rgb(0xb45309).into()
            },
            danger: if dark {
                rgb(0xef4444).into()
            } else {
                rgb(0xdc2626).into()
            },
        };

        let weak = cx.weak_entity();
        let drag_weak = weak.clone();
        let mut root = div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .bg(palette.background)
            .text_color(palette.foreground)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.handle_modal_key_down(event, window, cx);
            }))
            .on_prepaint(move |_, window, _| {
                let move_weak = drag_weak.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture {
                        return;
                    }
                    let _ = move_weak.update(cx, |this, cx| {
                        if this.site_modal_drag_start.is_none() {
                            return;
                        }
                        if event.pressed_button == Some(MouseButton::Left) {
                            this.update_site_modal_drag(
                                f32::from(event.position.x),
                                f32::from(event.position.y),
                                cx,
                            );
                        } else {
                            this.site_modal_drag_start = None;
                            cx.notify();
                        }
                    });
                });
                let up_weak = drag_weak.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if phase != DispatchPhase::Capture || event.button != MouseButton::Left {
                        return;
                    }
                    let _ = up_weak.update(cx, |this, cx| {
                        if this.site_modal_drag_start.take().is_some() {
                            cx.notify();
                        }
                    });
                });
            })
            .child(self.title_bar(palette, cx))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(self.sidebar(cx, palette))
                    .child(div().h_full().w(px(1.0)).bg(palette.border))
                    .child(self.content(cx, palette)),
            );
        if let Some(modal) = self.modal_layer(palette, cx) {
            root = root.child(modal);
        }
        root
    }
}

/// Applies the app theme. Dark mode uses a lighter neutral palette than the
/// `gpui-component` default (which paints the window near-black), so switching
/// modes keeps the layout but avoids the heavy black look.
pub fn apply_theme(mode: ThemeMode, cx: &mut App) {
    Theme::change(mode, None, cx);
    if mode.is_dark() {
        apply_newenv_dark(cx);
    }
}

fn apply_newenv_dark(cx: &mut App) {
    // Starting from the registered dark config keeps the fonts, radii and
    // every color we do not override. Installing it through `apply_config`
    // also stores it as the global dark theme, so later `Dark` switches load
    // these colors instead of the near-black defaults.
    let mut config = (*Theme::global(cx).dark_theme).clone();
    config.name = "NewEnv Dark".into();

    let colors = &mut config.colors;
    colors.background = Some("neutral-900".into());
    colors.foreground = Some("neutral-50".into());
    colors.border = Some("neutral-800".into());
    colors.title_bar = Some("#1f1f1f".into());
    colors.title_bar_border = Some("neutral-800".into());
    colors.accent = Some("#3f3f3f".into());
    colors.accent_foreground = Some("neutral-50".into());
    colors.muted = Some("neutral-800".into());
    colors.muted_foreground = Some("neutral-400".into());
    colors.secondary = Some("#303030".into());
    colors.secondary_foreground = Some("neutral-50".into());
    colors.secondary_hover = Some("#3b3b3b".into());
    colors.secondary_active = Some("neutral-700".into());
    colors.popover = Some("#303030".into());
    colors.popover_foreground = Some("neutral-50".into());
    colors.group_box = Some("neutral-900".into());
    colors.list = Some("neutral-900".into());
    colors.list_even = Some("#1f1f1f66".into());
    colors.list_head = Some("#1f1f1f66".into());
    colors.list_hover = Some("#3f3f3f".into());
    colors.input = Some("neutral-700".into());
    colors.scrollbar_thumb = Some("neutral-600".into());
    colors.scrollbar_thumb_hover = Some("neutral-500".into());
    colors.sidebar = Some("neutral-900".into());
    colors.sidebar_border = Some("neutral-800".into());
    colors.sidebar_accent = Some("neutral-800".into());
    colors.tab_bar = Some("neutral-900".into());
    colors.tab_bar_segmented = Some("neutral-900".into());
    colors.status_bar = Some("#1f1f1f".into());
    colors.status_bar_border = Some("neutral-800".into());

    let config = Rc::new(config);
    Theme::update(cx, |theme| theme.apply_config(&config));
}

const THEME_FILE: &str = "theme.txt";

fn theme_pref_path() -> Option<std::path::PathBuf> {
    newenv_core::config::default_bootstrap_path()
        .ok()
        .map(|path| path.with_file_name(THEME_FILE))
}

pub fn load_theme_mode() -> Option<ThemeMode> {
    let path = theme_pref_path()?;
    let value = fs::read_to_string(path).ok()?;
    parse_theme_mode(&value)
}

fn parse_theme_mode(value: &str) -> Option<ThemeMode> {
    match value.trim() {
        "light" => Some(ThemeMode::Light),
        "dark" => Some(ThemeMode::Dark),
        _ => None,
    }
}

/// Preserve the previous ordering so newly created entries stay at the bottom.
fn merge_databases_order(
    old: Vec<String>,
    fetched: Vec<String>,
) -> Vec<String> {
    let mut result: Vec<String> = old
        .into_iter()
        .filter(|name| fetched.contains(name))
        .collect();
    for name in fetched {
        if !result.contains(&name) {
            result.push(name);
        }
    }
    result
}

fn is_reserved_db(postgres: bool, name: &str) -> bool {
    if postgres { newenv_core::postgresql_runtime::system(name) }
    else { newenv_core::mariadb_runtime::is_system_database(name) }
}

fn merge_users_order(
    old: Vec<newenv_core::mariadb_runtime::MariaDbUser>,
    fetched: Vec<newenv_core::mariadb_runtime::MariaDbUser>,
) -> Vec<newenv_core::mariadb_runtime::MariaDbUser> {
    let mut rows = fetched;
    rows.sort_by_key(|row| old.iter()
        .position(|prev| prev.user == row.user && prev.host == row.host)
        .unwrap_or(usize::MAX));
    rows
}

fn save_theme_mode(mode: ThemeMode) -> std::io::Result<()> {
    let Some(path) = theme_pref_path() else {
        return Ok(());
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, mode.name())
}

fn pending_cleanup_path(install_root: &Path) -> PathBuf {
    install_root
        .join("config")
        .join("pending-partial-cleanup.txt")
}

fn read_pending_cleanup_names(install_root: &Path) -> Vec<String> {
    let Ok(text) = fs::read_to_string(pending_cleanup_path(install_root)) else {
        return Vec::new();
    };
    text.lines()
        .map(str::trim)
        .filter(|stem| {
            !stem.is_empty()
                && Path::new(stem).file_name().and_then(|name| name.to_str()) == Some(*stem)
        })
        .map(str::to_string)
        .collect()
}

fn write_pending_cleanup_names(install_root: &Path, names: &[String]) {
    let path = pending_cleanup_path(install_root);
    if names.is_empty() {
        let _ = fs::remove_file(path);
    } else {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(path, names.join("\n"));
    }
}

fn add_pending_cleanup_name(install_root: &Path, stem: &str) {
    let mut names = read_pending_cleanup_names(install_root);
    if !names.iter().any(|name| name == stem) {
        names.push(stem.to_string());
        write_pending_cleanup_names(install_root, &names);
    }
}

fn remove_pending_cleanup_name(install_root: &Path, stem: &str) {
    let mut names = read_pending_cleanup_names(install_root);
    let before = names.len();
    names.retain(|name| name != stem);
    if names.len() != before {
        write_pending_cleanup_names(install_root, &names);
    }
}

fn cleanup_pending_partials(install_root: &Path) -> Vec<String> {
    let names = read_pending_cleanup_names(install_root);
    if names.is_empty() {
        return Vec::new();
    }
    let dir = newenv_core::downloads::downloads_dir(install_root);
    let mut remaining = Vec::new();
    for stem in names {
        let path = dir.join(format!("{stem}.part"));
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => remaining.push(stem),
        }
    }
    write_pending_cleanup_names(install_root, &remaining);
    remaining
}

fn artifact_partial_info(
    install_root: &Path,
    runtime: &str,
    version: &str,
    variant: &str,
) -> Option<(String, PathBuf)> {
    if let Ok(artifact) = newenv_core::runtime_artifact(runtime, version, variant) {
        let part_name = Path::new(&artifact.file_name).with_extension("part");
        let stem = part_name.file_stem()?.to_string_lossy().to_string();
        let path = newenv_core::downloads::downloads_dir(install_root).join(part_name);
        return Some((stem, path));
    }
    newenv_core::downloads::scan_partials(install_root)
        .into_iter()
        .find(|record| {
            record.runtime.as_deref() == Some(runtime)
                && record.version.as_deref() == Some(version)
                && record.variant.as_deref() == Some(variant)
        })
        .map(|record| (record.file_name, record.partial_path))
}

fn cleanup_deleted_partial(
    install_root: &Path,
    runtime: &str,
    version: &str,
    variant: &str,
    active: bool,
) -> Option<String> {
    let (stem, path) = artifact_partial_info(install_root, runtime, version, variant)?;
    add_pending_cleanup_name(install_root, &stem);
    let removed = match fs::remove_file(&path) {
        Ok(()) => true,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => true,
        Err(_) => false,
    };
    if removed && !active {
        remove_pending_cleanup_name(install_root, &stem);
    }
    Some(stem)
}

fn clear_pending_cleanup_for_artifact(
    install_root: &Path,
    runtime: &str,
    version: &str,
    variant: &str,
) {
    if let Some((stem, _)) = artifact_partial_info(install_root, runtime, version, variant) {
        remove_pending_cleanup_name(install_root, &stem);
    }
}

/// Installed builds keep bootstrap.json in the application directory. Open
/// the GUI for the first time and initialize that directory automatically,
/// using the PATH choice recorded by the installer when present.
fn load_jobs_from_history(install_root: &Path) -> (BTreeMap<u64, InstallJob>, u64) {
    let mut jobs = BTreeMap::new();
    let mut max_job_id = 0;
    if let Ok(history) = newenv_core::read_history(install_root) {
        for record in history.jobs {
            let Some(tab) = RuntimeTab::from_id(&record.runtime) else {
                continue;
            };
            let status = match record.status.as_str() {
                "finished" => JobStatus::Finished,
                "failed" => JobStatus::Failed,
                "paused" => JobStatus::Paused,
                "running" => JobStatus::Paused,
                _ => continue,
            };
            let interrupted = record.status == "running";
            let phase = if interrupted {
                "上次退出时未完成".to_string()
            } else {
                record.phase
            };
            max_job_id = max_job_id.max(record.id);
            jobs.insert(
                record.id,
                InstallJob {
                    id: record.id,
                    runtime: tab.id(),
                    version: record.version,
                    variant: record.variant,
                    downloaded: record.downloaded,
                    total: record.total,
                    speed: 0,
                    peak_speed: record.peak_speed,
                    phase,
                    source: record.source,
                    source_url: record.source_url,
                    status,
                    cancel: new_cancel_flag(),
                    started_at: record.started_at,
                    finished_at: record.finished_at,
                    duration_ms: record.duration_ms,
                    active_since: None,
                },
            );
        }
    }
    (jobs, max_job_id)
}

fn ensure_initialized() -> Result<(), String> {
    match Config::load() {
        Ok(config) => {
            let cli = config.install_root.join("newenv.exe");
            if cli.is_file() {
                newenv_core::ensure_binary(&config.install_root, &cli)
                    .map_err(|err| format!("复制 newenv.exe 到 bin 失败：{err}"))?;
            }
            let source = config.bin_dir().join("newenv.exe");
            let state = State::load(&config.install_root).map_err(|e| e.to_string())?;
            for runtime in state.active.keys() {
                newenv_core::ensure_shims(&config.install_root, runtime, &source)
                    .map_err(|e| format!("更新命令入口失败：{e}"))?;
            }
            let _ = newenv_core::refresh_python_script_shims(&config.install_root);
            newenv_core::config::clear_installer_marker(&config.install_root);
            return Ok(());
        }
        Err(NewEnvError::NotInitialized(_)) => {}
        Err(err) => return Err(err.to_string()),
    }

    let install_root = newenv_core::config::default_install_root()
        .map_err(|err| format!("无法确定安装目录：{err}"))?;
    let path_mode = newenv_core::config::installer_path_mode(&install_root);
    let config = newenv_core::config::init(newenv_core::InitOptions {
        install_root: Some(install_root.clone()),
        path_mode,
    })
    .map_err(|err| format!("自动初始化失败（{}）：{err}", install_root.display()))?;
    let cli = install_root.join("newenv.exe");
    if cli.is_file() {
        newenv_core::ensure_binary(&config.install_root, &cli)
            .map_err(|err| format!("复制 newenv.exe 到 bin 失败：{err}"))?;
    }
    newenv_core::config::clear_installer_marker(&install_root);
    Ok(())
}

fn load_data() -> Result<AppData, String> {
    let config = Config::load().map_err(|err| match err {
        NewEnvError::NotInitialized(message) => message,
        err => err.to_string(),
    })?;

    let state =
        State::load(&config.install_root).map_err(|err| format!("state.json 读取失败：{err}"))?;

    let available = BTreeMap::from([
        (
            "php",
            newenv_core::php_version_channels().unwrap_or_default(),
        ),
        (
            "python",
            newenv_core::python_version_channels().unwrap_or_default(),
        ),
        ("go", newenv_core::go_version_channels().unwrap_or_default()),
        (
            "java",
            newenv_core::java_version_channels().unwrap_or_default(),
        ),
        (
            "nginx",
            newenv_core::nginx_version_channels().unwrap_or_default(),
        ),
        (
            "tomcat",
            newenv_core::tomcat_version_channels().unwrap_or_default(),
        ),
        (
            "caddy",
            newenv_core::caddy_version_channels().unwrap_or_default(),
        ),
        (
            "mariadb",
            newenv_core::mariadb_version_channels().unwrap_or_default(),
        ),
        (
            "postgresql",
            newenv_core::postgresql_version_channels().unwrap_or_default(),
        ),
        (
            "sqlite",
            newenv_core::sqlite_version_channels().unwrap_or_default(),
        ),
        (
            "nodejs",
            newenv_core::nodejs_version_channels().unwrap_or_default(),
        ),
        (
            "mysql",
            newenv_core::mysql_version_channels().unwrap_or_default(),
        ),
        (
            "llvm-mingw",
            newenv_core::llvm_mingw_version_channels().unwrap_or_default(),
        ),
        (
            "maven",
            newenv_core::maven_version_channels().unwrap_or_default(),
        ),
        (
            "composer",
            newenv_core::composer_version_channels().unwrap_or_default(),
        ),
    ]);

    let bin_dir = config.bin_dir();
    let state_path = config.state_path();
    let cache_dir = config.install_root.join("cache").join("downloads");
    let logs_dir = config.install_root.join("logs");
    let path_contains_bin = config.path_contains_bin();
    let cache_bytes = newenv_core::cache_size(&config.install_root).unwrap_or(0);
    let cache_enabled = newenv_core::Settings::load(&config.install_root)
        .map(|settings| settings.cache_enabled)
        .unwrap_or(true);
    let mirrors = newenv_core::MirrorSettings::load(&config.install_root).unwrap_or_default();
    let _ = mirrors.sync_files(&config.install_root);

    let pending_cleanup = cleanup_pending_partials(&config.install_root);
    let mut downloads = newenv_core::refresh_snapshot(&config.install_root).unwrap_or_default();
    if !pending_cleanup.is_empty() {
        downloads
            .records
            .retain(|record| !pending_cleanup.contains(&record.file_name));
    }
    let (sites, sites_error) = match sites::load_sites(&config.install_root) {
        Ok(store) => (store.sites, None),
        Err(err) => (Vec::new(), Some(err)),
    };
    Ok(AppData {
        install_root: config.install_root,
        bootstrap_path: config.bootstrap_path,
        bin_dir,
        state_path,
        cache_dir,
        logs_dir,
        path_contains_bin,
        cache_bytes,
        cache_enabled,
        mirrors,
        libraries: newenv_core::library_statuses(),
        state,
        available,
        downloads,
        sites,
        sites_error,
    })
}

fn installed_versions(state: &State, runtime: &str) -> Vec<String> {
    let mut versions = state
        .installed
        .iter()
        .filter(|entry| entry.runtime == runtime)
        .map(|entry| entry.version.clone())
        .collect::<Vec<_>>();
    versions.sort_by(|left, right| version_cmp(right, left));
    versions.dedup();
    versions
}

fn default_version(state: &State, runtime: &str, versions: &[String]) -> Option<String> {
    state
        .active
        .get(runtime)
        .map(|key| key.version.clone())
        .filter(|version| versions.contains(version))
        .or_else(|| versions.first().cloned())
}

fn resolve_site_php_form_config(
    config: Option<&SitePhpConfig>,
    state: &State,
    version: Option<&str>,
    fallback_version: Option<&str>,
) -> SitePhpConfig {
    let version = version.or(fallback_version);
    let php_root = version.and_then(|version| sites::installed_runtime_root(state, "php", version));
    if let Some(config) = config.filter(|config| config.managed) {
        if let Some(root) = php_root.as_deref() {
            return config.effective(root);
        }
        let mut normalized = config.clone();
        normalized.normalize();
        return normalized;
    }
    php_site::default_php_config(php_root.as_deref())
}

fn new_input(
    window: &mut Window,
    cx: &mut Context<AppView>,
    value: &str,
    placeholder: &str,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder.to_string())
            .default_value(value.to_string())
    })
}

fn new_version_select(
    window: &mut Window,
    cx: &mut Context<AppView>,
    versions: &[String],
    selected: Option<&str>,
) -> VersionSelect {
    let items = versions
        .iter()
        .map(|version| SharedString::from(version.clone()))
        .collect::<Vec<_>>();
    let selected_index = selected
        .and_then(|value| versions.iter().position(|version| version == value))
        .map(IndexPath::new);
    cx.new(|cx| SelectState::new(SearchableVec::new(items), selected_index, window, cx))
}

#[cfg(test)]
mod tests {
    use super::parse_theme_mode;
    use gpui_kit::component::ThemeMode;

    #[test]
    fn parses_saved_theme_mode() {
        assert_eq!(parse_theme_mode("light"), Some(ThemeMode::Light));
        assert_eq!(parse_theme_mode(" dark\n"), Some(ThemeMode::Dark));
        assert_eq!(parse_theme_mode("system"), None);
    }
}


impl AppData {
    pub fn database_paths(&self, tab: RuntimeTab) -> MariaDbPaths {
        if tab == RuntimeTab::Postgres {
            MariaDbPaths::postgres(&self.install_root, &self.state)
        } else {
            MariaDbPaths::for_engine(&self.install_root, &self.state, tab == RuntimeTab::MySql)
        }
    }
}

const MARIADB_SWITCH_NOTICE: &str = "各版本使用独立的数据目录，切换版本不会迁移数据";
