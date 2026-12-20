use gpui_kit::{
    AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, Styled,
    assets::IconName,
    component::{
        Disableable, Icon,
        button::{Button, ButtonVariants},
        scroll::ScrollableElement,
    },
    div, px,
    prelude::FluentBuilder,
};

use crate::{
    app::{AppData, AppView, InstallJob, JobStatus},
    views::{Palette, runtimes::RuntimeTab},
};

/// Translate install phases emitted by the core worker into Chinese UI text.
pub(crate) fn display_phase(phase: &str) -> String {
    let phase = phase.trim();
    if phase.is_empty() {
        return "—".into();
    }
    if phase.contains("extracting archive") {
        return "正在解压（大型运行时可能需要一些时间）".into();
    }
    if phase.contains("verifying runtime") {
        return "正在校验运行时".into();
    }
    if phase.contains("using cached archive") {
        return "使用缓存压缩包（校验和一致）".into();
    }
    if phase.contains("completed partial download found") {
        return "发现已完成的缓存下载".into();
    }
    if phase.contains("invalid partial download discarded") {
        return "已丢弃无效的部分下载".into();
    }
    if phase.contains("resuming partial download") {
        return "继续部分下载".into();
    }
    if phase.contains("verifying checksum") {
        return "正在校验校验和".into();
    }
    if phase.contains("checksum mismatch") {
        return "校验和不匹配，已丢弃下载文件".into();
    }
    if let Some(rest) = phase.strip_prefix("source ") {
        if let Some((source, error)) = rest.split_once(" failed: ") {
            return format!("下载源 {source} 失败：{error}");
        }
    }
    if let Some(rest) = phase.strip_prefix("falling back to ") {
        return format!("切换到 {rest}");
    }
    if phase.contains("download interrupted") {
        return "下载中断，正在从断点重试".into();
    }
    phase.to_string()
}

fn job_time_text(job: &InstallJob) -> Option<String> {
    match job.status {
        JobStatus::Running => None,
        JobStatus::Paused => (job.duration_ms > 0).then(|| {
            format!(
                "已用 {}（暂停中）",
                devhub_core::format_duration_ms(job.duration_ms)
            )
        }),
        JobStatus::Finished | JobStatus::Failed => None,
    }
}

fn job_duration_text(job: &InstallJob) -> Option<String> {
    if !matches!(job.status, JobStatus::Finished | JobStatus::Failed) {
        return None;
    }
    if job.started_at.is_none() && job.finished_at.is_none() && job.duration_ms == 0 {
        return None;
    }
    Some(format!(
        "用时 {}",
        devhub_core::format_duration_ms(job.duration_ms)
    ))
}

/// True when a job already tracks the same runtime/version/variant as this
/// leftover partial, so the partial row would be a duplicate.
fn partial_is_covered(record: &devhub_core::DownloadRecord, jobs: &[&InstallJob]) -> bool {
    let (Some(runtime), Some(version), Some(variant)) = (
        record.runtime.as_deref(),
        record.version.as_deref(),
        record.variant.as_deref(),
    ) else {
        // Without manifest metadata there is no safe way to match, so keep the
        // row visible and let the user decide.
        return false;
    };
    jobs.iter().any(|job| {
        job.runtime == runtime && job.version == version && job.variant == variant
    })
}

fn status_text(status: JobStatus) -> &'static str {
    match status {
        JobStatus::Running => "进行中",
        JobStatus::Paused => "已暂停",
        JobStatus::Finished => "已完成",
        JobStatus::Failed => "失败",
    }
}

pub fn content(
    jobs: &[&InstallJob],
    resumable: &[devhub_core::DownloadRecord],
    data: Option<&AppData>,
    confirm_clear: bool,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let unfinished = jobs
        .iter()
        .filter(|job| matches!(job.status, JobStatus::Running | JobStatus::Paused))
        .count();

    // A partial row and a job row describing the same file are one thing.
    // Once a job covers a file, its leftover `.part` must not appear as a
    // separate entry, otherwise resuming looks like it spawned a new download.
    let resumable: Vec<&devhub_core::DownloadRecord> = resumable
        .iter()
        .filter(|record| !partial_is_covered(record, jobs))
        .collect();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .overflow_hidden()
        .p_6()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(div().text_xl().child("下载管理"))
                        .child(
                            Button::new("downloads-clear")
                                .ghost()
                                .label("清空记录")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.request_clear_jobs(cx)
                                })),
                        ),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(palette.muted)
                        .child(format!(
                            "共 {} 条记录，{} 条未完成；多个工具可以同时下载，暂停后可从断点继续",
                            jobs.len(),
                            unfinished
                        )),
                ),
        )
        .child(
            if confirm_clear {
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .p_3()
                    .bg(palette.accent)
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .child("存在未下载完成或已暂停的工具，确认删除所有下载记录吗？"),
                    )
                    .child(
                        Button::new("clear-cancel")
                            .ghost()
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_clear_jobs(cx))),
                    )
                    .child(
                        Button::new("clear-confirm")
                            .danger()
                            .label("确认删除")
                            .on_click(cx.listener(|this, _, _, cx| this.confirm_clear_jobs(cx))),
                    )
                    .into_any_element()
            } else {
                div().into_any_element()
            },
        )
        .child(
            if jobs.is_empty() && resumable.is_empty() {
                div()
                    .flex_1()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(div().text_base().child("暂无下载记录"))
                    .into_any_element()
            } else {
                div()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .overflow_scrollbar()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .when(!resumable.is_empty(), |el| {
                        el.child(
                            div()
                                .w_full()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(palette.muted)
                                        .child(format!("{} 个未完成的下载", resumable.len())),
                                )
                                .children(
                                    resumable
                                        .iter()
                                        .map(|record| resumable_row(record, palette, cx)),
                                ),
                        )
                    })
                    .children(jobs.iter().map(|job| job_row(job, data, palette, cx)))
                    .into_any_element()
            },
        )
}

fn resumable_row(
    record: &devhub_core::DownloadRecord,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let label = record
        .runtime
        .as_deref()
        .and_then(RuntimeTab::from_id)
        .map(RuntimeTab::label)
        .unwrap_or("未知来源");
    let detail = match (&record.version, &record.variant) {
        (Some(version), Some(variant)) => format!("{version} ({variant})"),
        (Some(version), None) => version.clone(),
        _ => record.file_name.clone(),
    };
    let progress = match record.total {
        Some(total) if total > 0 => {
            let percent = (record.downloaded as f64 / total as f64 * 100.0).min(100.0) as u32;
            format!(
                "{} / {}  ({}%)",
                devhub_core::format_bytes(record.downloaded),
                devhub_core::format_bytes(total),
                percent
            )
        }
        _ => devhub_core::format_bytes(record.downloaded),
    };
    let known = record.runtime.is_some();
    let file_name = record.file_name.clone();
    let delete_name = record.file_name.clone();

    div()
        .w_full()
        .flex()
        .flex_row()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .child(div().w(px(4.0)).flex_shrink_0().bg(palette.warning))
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .bg(palette.background)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().text_sm().child(label))
                        .child(div().text_xs().text_color(palette.muted).child(detail)),
                )
                .child(div().text_xs().text_color(palette.muted).child(progress)),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .pr_3()
                .child(
                    Button::new(format!("resume-{file_name}"))
                        .ghost()
                        .label("继续")
                        .disabled(!known)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.resume_partial(&file_name, cx);
                        })),
                )
                .child(
                    Button::new(format!("discard-{delete_name}"))
                        .ghost()
                        .label("删除")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.discard_partial(&delete_name, cx);
                        })),
                ),
        )
        .into_any_element()
}

fn status_tone(status: JobStatus, palette: Palette) -> Hsla {
    match status {
        JobStatus::Running => palette.info,
        JobStatus::Paused => palette.warning,
        JobStatus::Finished => palette.success,
        JobStatus::Failed => palette.danger,
    }
}

fn job_speed_text(job: &InstallJob) -> String {
    if job.status == JobStatus::Running {
        if job.speed > 0 {
            format!("{} /s", devhub_core::format_bytes(job.speed))
        } else {
            "—".to_string()
        }
    } else if job.status == JobStatus::Finished && job.peak_speed > 0 {
        format!("峰值 {} /s", devhub_core::format_bytes(job.peak_speed))
    } else {
        "—".to_string()
    }
}

fn job_activation_state(
    job: &InstallJob,
    state: Option<&devhub_core::State>,
) -> (bool, bool) {
    let Some(state) = state else {
        return (false, false);
    };
    if RuntimeTab::from_id(job.runtime).is_none() {
        return (false, false);
    }
    let installed = state.installed.iter().any(|entry| {
        entry.runtime == job.runtime
            && entry.version == job.version
            && entry.variant == job.variant
    });
    let active = installed
        && state
            .active
            .get(job.runtime)
            .is_some_and(|key| key.version == job.version && key.variant == job.variant);
    (installed, active)
}

fn job_row(
    job: &InstallJob,
    data: Option<&AppData>,
    palette: Palette,
    cx: &mut Context<AppView>,
) -> AnyElement {
    let label = RuntimeTab::from_id(job.runtime)
        .map(RuntimeTab::label)
        .unwrap_or("运行时");
    let (installed, active) = job_activation_state(job, data.map(|data| &data.state));
    let tone = status_tone(job.status, palette);
    let speed = job_speed_text(job);
    let progress = match (job.downloaded, job.total) {
        (_, Some(total)) if total > 0 => {
            let percent = (job.downloaded as f64 / total as f64 * 100.0).min(100.0) as u32;
            format!(
                "{} / {}  ({}%)",
                devhub_core::format_bytes(job.downloaded),
                devhub_core::format_bytes(total),
                percent
            )
        }
        _ => match job.status {
            JobStatus::Running => display_phase(&job.phase),
            JobStatus::Paused | JobStatus::Finished | JobStatus::Failed => String::new(),
        },
    };
    let time_text = job_time_text(job);
    let duration_text = job_duration_text(job);
    let source_parts = if job.source_url.is_empty() {
        if job.source.is_empty() {
            None
        } else {
            Some(devhub_core::SourceDisplayParts {
                prefix: String::new(),
                subject: job.source.clone(),
                suffix: String::new(),
            })
        }
    } else {
        Some(devhub_core::source_display_parts(
            &job.source,
            &job.source_url,
            Some(label),
        ))
    };

    let source_line = if let Some(parts) = source_parts {
        div()
            .flex()
            .flex_row()
            .items_center()
            .min_w(px(0.0))
            .text_xs()
            .child(
                div()
                    .text_color(palette.muted)
                    .child(parts.prefix),
            )
            .child(
                div()
                    .text_color(palette.foreground)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(parts.subject),
            )
            .child(
                div()
                    .text_color(palette.muted)
                    .child(parts.suffix),
            )
            .into_any_element()
    } else {
        div()
            .text_xs()
            .text_color(palette.muted)
            .child("—")
            .into_any_element()
    };

    div()
        .w_full()
        .flex()
        .flex_row()
        .rounded_md()
        .border_1()
        .border_color(palette.border)
        .overflow_hidden()
        .child(div().w(px(4.0)).flex_shrink_0().bg(tone))
        .child(
            div()
                .relative()
                .flex_1()
                .min_w(px(0.0))
                .flex()
                .flex_col()
                .gap_2()
                .p_3()
                .bg(palette.surface)
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .pr(px(28.0))
                        .gap_3()
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w(px(0.0))
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .whitespace_nowrap()
                                        .child(format!("{label} {}", job.version)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.muted)
                                        .whitespace_nowrap()
                                        .child(format!("#{}", job.id)),
                                ),
                        ),
                )
                .when(!progress.is_empty(), |this| {
                    this.child(
                        div()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(progress),
                    )
                })
                .when_some(time_text, |this, time| {
                    this.child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .text_xs()
                            .text_color(palette.muted)
                            .child(
                                Icon::new(IconName::Clock)
                                    .size(px(12.0))
                                    .text_color(palette.muted),
                            )
                            .child(time),
                    )
                })
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_3()
                        .child(div().flex_1().min_w(px(0.0)).child(source_line))
                        .child({
                            let id = job.id;
                            let action: Option<AnyElement> = match job.status {
                                JobStatus::Running => Some(
                                    Button::new(format!("pause-{id}"))
                                        .ghost()
                                        .label("暂停")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.pause_job(id, cx)
                                        }))
                                        .into_any_element(),
                                ),
                                JobStatus::Paused => Some(
                                    Button::new(format!("resume-{id}"))
                                        .ghost()
                                        .label("继续")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.resume_job(id, cx)
                                        }))
                                        .into_any_element(),
                                ),
                                JobStatus::Failed => Some(
                                    Button::new(format!("retry-{id}"))
                                        .ghost()
                                        .label("重试")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.retry_job(id, cx)
                                        }))
                                        .into_any_element(),
                                ),
                                JobStatus::Finished if installed => Some(if active {
                                    Button::new(format!("activated-{id}"))
                                        .compact()
                                        .secondary()
                                        .label("已启用")
                                        .tooltip("当前已启用版本")
                                        .disabled(true)
                                        .into_any_element()
                                } else {
                                    Button::new(format!("activate-job-{id}"))
                                        .compact()
                                        .secondary()
                                        .label("启用")
                                        .tooltip("启用此版本")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.activate_job(id, cx)
                                        }))
                                        .into_any_element()
                                }),
                                JobStatus::Finished => None,
                            };
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .flex_shrink_0()
                                .gap_3()
                                .when_some(duration_text, |this, duration| {
                                    this.child(
                                        div()
                                            .text_xs()
                                            .text_color(palette.muted)
                                            .whitespace_nowrap()
                                            .child(duration),
                                    )
                                })
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(palette.muted)
                                        .whitespace_nowrap()
                                        .child(speed),
                                )
                                .child(
                                    div()
                                        .flex_shrink_0()
                                        .px_2()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(tone.opacity(0.14))
                                        .text_xs()
                                        .text_color(tone)
                                        .child(status_text(job.status)),
                                )
                                .when_some(action, |this, action| this.child(action))
                        }),
                )
                .child({
                    let id = job.id;
                    div()
                        .absolute()
                        .top(px(2.0))
                        .right(px(2.0))
                        .child(
                            Button::new(format!("remove-{id}"))
                                .compact()
                                .ghost()
                                .icon(IconName::X)
                                .tooltip("删除任务")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_job(id, cx)
                                })),
                        )
                }),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(
        runtime: Option<&str>,
        version: Option<&str>,
        variant: Option<&str>,
    ) -> devhub_core::DownloadRecord {
        devhub_core::DownloadRecord {
            file_name: "mysql-5.7.38-winx64".into(),
            partial_path: std::path::PathBuf::from("cache/downloads/mysql-5.7.38-winx64.part"),
            downloaded: 1024,
            total: Some(2048),
            runtime: runtime.map(str::to_string),
            version: version.map(str::to_string),
            variant: variant.map(str::to_string),
            updated_at: Some("2026-12-14T00:00:00Z".into()),
        }
    }

    fn job(runtime: &'static str, version: &str, variant: &str) -> InstallJob {
        InstallJob {
            id: 1,
            runtime,
            version: version.into(),
            variant: variant.into(),
            downloaded: 0,
            total: None,
            speed: 0,
            peak_speed: 0,
            phase: String::new(),
            source: String::new(),
            source_url: String::new(),
            status: JobStatus::Running,
            cancel: crate::install_task::new_cancel_flag(),
            started_at: None,
            finished_at: None,
            duration_ms: 0,
            active_since: None,
        }
    }

    fn installed(runtime: &str, version: &str, variant: &str) -> devhub_core::InstalledRuntime {
        devhub_core::InstalledRuntime {
            runtime: runtime.into(),
            version: version.into(),
            variant: variant.into(),
            path: std::path::PathBuf::from("versions"),
            source_url: String::new(),
            sha256: String::new(),
            installed_at: String::new(),
            status: "installed".into(),
            commands: std::collections::BTreeMap::new(),
        }
    }

    fn state(
        installed: Vec<devhub_core::InstalledRuntime>,
        active: &[(&str, &str, &str)],
    ) -> devhub_core::State {
        devhub_core::State {
            schema_version: 2,
            active: active
                .iter()
                .map(|(runtime, version, variant)| {
                    (
                        (*runtime).to_string(),
                        devhub_core::RuntimeKey {
                            version: (*version).into(),
                            variant: (*variant).into(),
                        },
                    )
                })
                .collect(),
            installed,
            env_ownership: std::collections::BTreeMap::new(),
        }
    }

    #[test]
    fn finished_job_can_enable_only_when_installed_and_not_active() {
        let job = job("php", "8.4.28", "nts-x64");
        let installed_state = state(vec![installed("php", "8.4.28", "nts-x64")], &[]);
        assert_eq!(job_activation_state(&job, Some(&installed_state)), (true, false));

        let active_state = state(
            vec![installed("php", "8.4.28", "nts-x64")],
            &[("php", "8.4.28", "nts-x64")],
        );
        assert_eq!(job_activation_state(&job, Some(&active_state)), (true, true));
    }

    #[test]
    fn finished_job_hides_enable_after_uninstall_or_variant_mismatch() {
        let job = job("php", "8.4.28", "nts-x64");
        let uninstalled = state(vec![], &[]);
        assert_eq!(job_activation_state(&job, Some(&uninstalled)), (false, false));

        let wrong_variant = state(vec![installed("php", "8.4.28", "ts-x64")], &[]);
        assert_eq!(job_activation_state(&job, Some(&wrong_variant)), (false, false));
        assert_eq!(job_activation_state(&job, None), (false, false));
    }

    #[test]
    fn partial_is_hidden_once_a_job_covers_it() {
        let partial = record(Some("mysql"), Some("5.7.38"), Some("windows-x64"));
        let jobs = [job("mysql", "5.7.38", "windows-x64")];
        let refs: Vec<&InstallJob> = jobs.iter().collect();
        assert!(partial_is_covered(&partial, &refs));
    }

    #[test]
    fn partial_stays_visible_for_other_versions() {
        let partial = record(Some("mysql"), Some("5.7.38"), Some("windows-x64"));
        let jobs = [job("mysql", "5.7.37", "windows-x64")];
        let refs: Vec<&InstallJob> = jobs.iter().collect();
        assert!(!partial_is_covered(&partial, &refs));

        let other_runtime = [job("mariadb", "5.7.38", "windows-x64")];
        let refs: Vec<&InstallJob> = other_runtime.iter().collect();
        assert!(!partial_is_covered(&partial, &refs));
    }

    #[test]
    fn unknown_partial_is_never_hidden() {
        let partial = record(None, None, None);
        let jobs = [job("mysql", "5.7.38", "windows-x64")];
        let refs: Vec<&InstallJob> = jobs.iter().collect();
        assert!(!partial_is_covered(&partial, &refs));
    }

    #[test]
    fn finished_job_shows_peak_speed() {
        let mut finished = job("python", "3.15.3", "embeddable-x64");
        finished.status = JobStatus::Finished;
        finished.peak_speed = 3 * 1024 * 1024;
        assert!(job_speed_text(&finished).starts_with("峰值 "));

        let mut running = job("python", "3.15.3", "embeddable-x64");
        running.speed = 2 * 1024 * 1024;
        running.peak_speed = 3 * 1024 * 1024;
        assert_eq!(
            job_speed_text(&running),
            format!("{} /s", devhub_core::format_bytes(running.speed))
        );

        let mut cached = job("python", "3.15.3", "embeddable-x64");
        cached.status = JobStatus::Finished;
        assert_eq!(job_speed_text(&cached), "—");
    }

    #[test]
    fn translates_english_worker_phases() {
        assert_eq!(
            display_phase("extracting archive (large runtimes can take a while)"),
            "正在解压（大型运行时可能需要一些时间）"
        );
        assert_eq!(display_phase("verifying runtime"), "正在校验运行时");
        assert_eq!(
            display_phase("using cached archive (checksum matches)"),
            "使用缓存压缩包（校验和一致）"
        );
        assert_eq!(display_phase("verifying checksum"), "正在校验校验和");
        assert_eq!(
            display_phase("source tuna failed: timeout"),
            "下载源 tuna 失败：timeout"
        );
        assert_eq!(display_phase("falling back to official"), "切换到 official");
        assert_eq!(
            display_phase("download interrupted; retrying from the last byte"),
            "下载中断，正在从断点重试"
        );
        assert_eq!(display_phase("正在下载"), "正在下载");
        assert_eq!(display_phase(""), "—");
    }

    #[test]
    fn formats_completion_time_and_duration() {
        let mut finished = job("go", "1.27.5", "amd64");
        finished.status = JobStatus::Finished;
        finished.started_at = Some(1_797_000_000);
        finished.finished_at = Some(1_797_000_075);
        finished.duration_ms = 75_000;
        let text = job_time_text(&finished);
        assert!(text.is_none(), "finished job should not show a completion time line");
        assert_eq!(
            job_duration_text(&finished).as_deref(),
            Some("用时 1 分 15 秒")
        );

        let mut failed = job("go", "1.27.5", "amd64");
        failed.status = JobStatus::Failed;
        failed.finished_at = Some(1_797_000_075);
        failed.duration_ms = 1_500;
        let text = job_time_text(&failed);
        assert!(text.is_none(), "failed job should not show a failure time line");
        assert_eq!(job_duration_text(&failed).as_deref(), Some("用时 1.5 秒"));

        let mut running = job("go", "1.27.5", "amd64");
        running.started_at = Some(1_797_000_000);
        assert!(job_time_text(&running).is_none());
        assert!(job_duration_text(&running).is_none());

        let legacy = job("go", "1.27.5", "amd64");
        assert!(job_time_text(&legacy).is_none());
    }
}
