#[derive(Clone, Copy, Debug, Default)]
pub struct SystemMetrics {
    pub app_memory: u64,
    pub cpu_percent: f32,
    pub memory_used: u64,
    pub memory_total: u64,
}

#[derive(Debug, Default)]
pub struct SystemSampler {
    idle: u64,
    kernel: u64,
    user: u64,
}

impl SystemSampler {
    pub fn new() -> Self {
        let mut sampler = Self::default();
        if let Some((idle, kernel, user)) = system_times() {
            sampler.idle = idle;
            sampler.kernel = kernel;
            sampler.user = user;
        }
        sampler
    }

    pub fn sample(&mut self) -> SystemMetrics {
        let (idle, kernel, user) = system_times().unwrap_or((self.idle, self.kernel, self.user));
        let idle_delta = idle.saturating_sub(self.idle);
        let kernel_delta = kernel.saturating_sub(self.kernel);
        let user_delta = user.saturating_sub(self.user);
        self.idle = idle;
        self.kernel = kernel;
        self.user = user;

        let total_delta = kernel_delta.saturating_add(user_delta);
        let cpu_percent = if total_delta == 0 {
            0.0
        } else {
            ((total_delta.saturating_sub(idle_delta)) as f32 / total_delta as f32) * 100.0
        };

        let (memory_used, memory_total) = memory_status().unwrap_or((0, 0));
        SystemMetrics {
            app_memory: process_private_working_set().unwrap_or(0),
            cpu_percent,
            memory_used,
            memory_total,
        }
    }
}

#[cfg(windows)]
mod platform {
    use std::{ffi::c_void, mem::size_of};

    type Bool = i32;
    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct FileTime {
        low: u32,
        high: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_physical: u64,
        available_physical: u64,
        total_page_file: u64,
        available_page_file: u64,
        total_virtual: u64,
        available_virtual: u64,
        available_extended_virtual: u64,
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
    }

    /// PROCESS_MEMORY_COUNTERS_EX2。多出 PrivateUsage / PrivateWorkingSetSize /
    /// SharedCommitUsage 三个字段；任务管理器“内存”列对应 PrivateWorkingSetSize。
    /// 自 Windows 10 22H2（2023-09 累积更新）起可用。
    #[repr(C)]
    #[derive(Default)]
    struct ProcessMemoryCountersEx2 {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        quota_peak_paged_pool_usage: usize,
        quota_paged_pool_usage: usize,
        quota_peak_non_paged_pool_usage: usize,
        quota_non_paged_pool_usage: usize,
        pagefile_usage: usize,
        peak_pagefile_usage: usize,
        private_usage: usize,
        private_working_set_size: usize,
        shared_commit_usage: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetSystemTimes(idle: *mut FileTime, kernel: *mut FileTime, user: *mut FileTime) -> Bool;
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> Bool;
        fn GetCurrentProcess() -> Handle;
    }

    #[link(name = "psapi")]
    unsafe extern "system" {
        fn GetProcessMemoryInfo(
            process: Handle,
            counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> Bool;
    }

    fn filetime_to_u64(value: FileTime) -> u64 {
        ((value.high as u64) << 32) | value.low as u64
    }

    pub(super) fn system_times() -> Option<(u64, u64, u64)> {
        let mut idle = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        Some((
            filetime_to_u64(idle),
            filetime_to_u64(kernel),
            filetime_to_u64(user),
        ))
    }

    pub(super) fn memory_status() -> Option<(u64, u64)> {
        let mut status = MemoryStatusEx {
            length: size_of::<MemoryStatusEx>() as u32,
            ..Default::default()
        };
        if unsafe { GlobalMemoryStatusEx(&mut status) } == 0 {
            return None;
        }
        Some((
            status
                .total_physical
                .saturating_sub(status.available_physical),
            status.total_physical,
        ))
    }

    pub(super) fn process_working_set() -> Option<u64> {
        let mut counters = ProcessMemoryCounters {
            cb: size_of::<ProcessMemoryCounters>() as u32,
            page_fault_count: 0,
            peak_working_set_size: 0,
            working_set_size: 0,
            quota_peak_paged_pool_usage: 0,
            quota_paged_pool_usage: 0,
            quota_peak_non_paged_pool_usage: 0,
            quota_non_paged_pool_usage: 0,
            pagefile_usage: 0,
            peak_pagefile_usage: 0,
        };
        let process = unsafe { GetCurrentProcess() };
        if unsafe {
            GetProcessMemoryInfo(
                process,
                &mut counters,
                size_of::<ProcessMemoryCounters>() as u32,
            )
        } == 0
        {
            return None;
        }
        Some(counters.working_set_size as u64)
    }

    /// 返回任务管理器“内存”列同口径的专用工作集。
    /// 系统不支持 EX2 结构（Win10 22H2 2023-09 之前）时回退到总工作集。
    pub(super) fn process_private_working_set() -> Option<u64> {
        let mut counters = ProcessMemoryCountersEx2 {
            cb: size_of::<ProcessMemoryCountersEx2>() as u32,
            ..Default::default()
        };
        let process = unsafe { GetCurrentProcess() };
        if unsafe {
            GetProcessMemoryInfo(
                process,
                &mut counters as *mut _ as *mut ProcessMemoryCounters,
                size_of::<ProcessMemoryCountersEx2>() as u32,
            )
        } == 0
        {
            return process_working_set();
        }
        Some(counters.private_working_set_size as u64)
    }
}

#[cfg(not(windows))]
mod platform {
    pub(super) fn system_times() -> Option<(u64, u64, u64)> {
        None
    }

    pub(super) fn memory_status() -> Option<(u64, u64)> {
        None
    }

    pub(super) fn process_working_set() -> Option<u64> {
        None
    }

    pub(super) fn process_private_working_set() -> Option<u64> {
        None
    }
}

use platform::{memory_status, process_private_working_set, system_times};

impl SystemMetrics {
    pub fn memory_percent(&self) -> f32 {
        if self.memory_total == 0 {
            0.0
        } else {
            (self.memory_used as f32 / self.memory_total as f32) * 100.0
        }
    }
}
