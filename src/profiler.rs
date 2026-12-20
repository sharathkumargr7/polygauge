use crate::json::JsonValue;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const MAX_CAPTURE_BYTES: usize = 64 * 1024;
const MAX_MEMORY_SAMPLES: usize = 400;

#[derive(Debug, Clone)]
pub struct MemorySample {
    pub time_ms: f64,
    pub rss_bytes: u64,
}

impl MemorySample {
    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert("time_ms".to_string(), JsonValue::from_f64(self.time_ms));
        map.insert("rss_bytes".to_string(), JsonValue::from_u64(self.rss_bytes));
        JsonValue::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct RunMeasurement {
    pub wall_time_ns: u64,
    pub os_wall_time_ns: Option<u64>,
    pub user_cpu_ns: u64,
    pub kernel_cpu_ns: u64,
    pub cpu_cycles: u64,
    pub peak_rss_bytes: u64,
    pub peak_commit_bytes: u64,
    pub peak_job_memory_bytes: u64,
    pub page_faults: u64,
    pub exit_code: i32,
    pub timed_out: bool,
    pub oom_killed: bool,
    pub is_outlier: bool,
    pub stdout: String,
    pub stderr: String,
    pub memory_timeline: Vec<MemorySample>,
}

impl RunMeasurement {
    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert(
            "wall_time_ms".to_string(),
            JsonValue::from_f64(self.wall_time_ns as f64 / 1_000_000.0),
        );
        map.insert(
            "wall_time_ns".to_string(),
            JsonValue::from_u64(self.wall_time_ns),
        );
        if let Some(os_ns) = self.os_wall_time_ns {
            map.insert(
                "os_wall_time_ms".to_string(),
                JsonValue::from_f64(os_ns as f64 / 1_000_000.0),
            );
        }
        map.insert(
            "user_cpu_ms".to_string(),
            JsonValue::from_f64(self.user_cpu_ns as f64 / 1_000_000.0),
        );
        map.insert(
            "kernel_cpu_ms".to_string(),
            JsonValue::from_f64(self.kernel_cpu_ns as f64 / 1_000_000.0),
        );
        map.insert(
            "total_cpu_ms".to_string(),
            JsonValue::from_f64((self.user_cpu_ns + self.kernel_cpu_ns) as f64 / 1_000_000.0),
        );
        map.insert(
            "cpu_cycles".to_string(),
            JsonValue::from_u64(self.cpu_cycles),
        );
        map.insert(
            "peak_rss_bytes".to_string(),
            JsonValue::from_u64(self.peak_rss_bytes),
        );
        map.insert(
            "peak_commit_bytes".to_string(),
            JsonValue::from_u64(self.peak_commit_bytes),
        );
        map.insert(
            "peak_job_memory_bytes".to_string(),
            JsonValue::from_u64(self.peak_job_memory_bytes),
        );
        map.insert(
            "page_faults".to_string(),
            JsonValue::from_u64(self.page_faults),
        );
        map.insert(
            "exit_code".to_string(),
            JsonValue::from_i64(self.exit_code as i64),
        );
        map.insert("timed_out".to_string(), JsonValue::Bool(self.timed_out));
        map.insert("oom_killed".to_string(), JsonValue::Bool(self.oom_killed));
        map.insert("is_outlier".to_string(), JsonValue::Bool(self.is_outlier));
        JsonValue::Object(map)
    }
}

fn read_capped<R: Read>(mut reader: R) -> String {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let mut truncated = false;
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if buf.len() < MAX_CAPTURE_BYTES {
                    let remaining = MAX_CAPTURE_BYTES - buf.len();
                    let take = n.min(remaining);
                    buf.extend_from_slice(&chunk[..take]);
                    if take < n {
                        truncated = true;
                    }
                } else {
                    truncated = true;
                }
            }
            Err(_) => break,
        }
    }
    let mut s = String::from_utf8_lossy(&buf).to_string();
    if truncated {
        s.push_str("\n... [output truncated at 64 KB]");
    }
    s
}

#[cfg(windows)]
mod win_ffi {
    use std::ffi::c_void;
    use std::ptr;

    pub const WAIT_TIMEOUT: u32 = 0x0000_0102;
    pub const JOB_OBJECT_EXTENDED_LIMIT_INFO_CLASS: u32 = 9;
    pub const JOB_OBJECT_LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
    pub const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct FileTime {
        pub dw_low_date_time: u32,
        pub dw_high_date_time: u32,
    }

    impl FileTime {
        pub fn to_100ns(self) -> u64 {
            ((self.dw_high_date_time as u64) << 32) | (self.dw_low_date_time as u64)
        }
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct ProcessMemoryCounters {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct JobObjectBasicLimitInformation {
        pub per_process_user_time_limit: i64,
        pub per_job_user_time_limit: i64,
        pub limit_flags: u32,
        pub minimum_working_set_size: usize,
        pub maximum_working_set_size: usize,
        pub active_process_limit: u32,
        pub affinity: usize,
        pub priority_class: u32,
        pub scheduling_class: u32,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct IoCounters {
        pub read_operation_count: u64,
        pub write_operation_count: u64,
        pub other_operation_count: u64,
        pub read_transfer_count: u64,
        pub write_transfer_count: u64,
        pub other_transfer_count: u64,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct JobObjectExtendedLimitInformation {
        pub basic_limit_information: JobObjectBasicLimitInformation,
        pub io_info: IoCounters,
        pub process_memory_limit: usize,
        pub job_memory_limit: usize,
        pub peak_process_memory_used: usize,
        pub peak_job_memory_used: usize,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn WaitForSingleObject(h_handle: *mut c_void, dw_milliseconds: u32) -> u32;
        pub fn GetProcessTimes(
            h_process: *mut c_void,
            lp_creation_time: *mut FileTime,
            lp_exit_time: *mut FileTime,
            lp_kernel_time: *mut FileTime,
            lp_user_time: *mut FileTime,
        ) -> i32;
        pub fn QueryProcessCycleTime(h_process: *mut c_void, cycle_time: *mut u64) -> i32;
        pub fn K32GetProcessMemoryInfo(
            process: *mut c_void,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
        pub fn CreateJobObjectW(
            lp_job_attributes: *mut c_void,
            lp_name: *const u16,
        ) -> *mut c_void;
        pub fn AssignProcessToJobObject(h_job: *mut c_void, h_process: *mut c_void) -> i32;
        pub fn SetInformationJobObject(
            h_job: *mut c_void,
            job_object_info_class: u32,
            lp_job_object_info: *mut c_void,
            cb_job_object_info_length: u32,
        ) -> i32;
        pub fn QueryInformationJobObject(
            h_job: *mut c_void,
            job_object_info_class: u32,
            lp_job_object_info: *mut c_void,
            cb_job_object_info_length: u32,
            lp_return_length: *mut u32,
        ) -> i32;
        pub fn CloseHandle(h_object: *mut c_void) -> i32;
    }

    pub struct JobHandle {
        raw: *mut c_void,
    }

    impl JobHandle {
        pub fn create(max_memory_bytes: Option<u64>) -> Option<Self> {
            let raw = unsafe { CreateJobObjectW(ptr::null_mut(), ptr::null()) };
            if raw.is_null() {
                return None;
            }
            let job = Self { raw };
            let mut info = JobObjectExtendedLimitInformation::default();
            info.basic_limit_information.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if let Some(limit) = max_memory_bytes {
                if limit > 0 {
                    info.basic_limit_information.limit_flags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
                    info.job_memory_limit = limit as usize;
                }
            }
            let ok = unsafe {
                SetInformationJobObject(
                    job.raw,
                    JOB_OBJECT_EXTENDED_LIMIT_INFO_CLASS,
                    (&mut info as *mut JobObjectExtendedLimitInformation).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                )
            };
            if ok == 0 {
                // Keep job alive even if limit flags weren't accepted by a nested job policy
                return Some(job);
            }
            Some(job)
        }

        pub fn assign(&self, process_handle: *mut c_void) -> bool {
            unsafe { AssignProcessToJobObject(self.raw, process_handle) != 0 }
        }

        pub fn query_peak_memory(&self) -> Option<u64> {
            let mut info = JobObjectExtendedLimitInformation::default();
            let mut ret_len: u32 = 0;
            let ok = unsafe {
                QueryInformationJobObject(
                    self.raw,
                    JOB_OBJECT_EXTENDED_LIMIT_INFO_CLASS,
                    (&mut info as *mut JobObjectExtendedLimitInformation).cast::<c_void>(),
                    std::mem::size_of::<JobObjectExtendedLimitInformation>() as u32,
                    &mut ret_len,
                )
            };
            if ok != 0 {
                Some(info.peak_job_memory_used as u64)
            } else {
                None
            }
        }
    }

    impl Drop for JobHandle {
        fn drop(&mut self) {
            if !self.raw.is_null() {
                unsafe {
                    CloseHandle(self.raw);
                }
            }
        }
    }

    pub fn query_memory(handle: *mut c_void) -> Option<ProcessMemoryCounters> {
        let mut pmc = ProcessMemoryCounters {
            cb: std::mem::size_of::<ProcessMemoryCounters>() as u32,
            ..Default::default()
        };
        let ok = unsafe { K32GetProcessMemoryInfo(handle, &mut pmc, pmc.cb) };
        if ok != 0 {
            Some(pmc)
        } else {
            None
        }
    }

    pub fn query_times(handle: *mut c_void) -> Option<(u64, u64, u64)> {
        let mut creation = FileTime::default();
        let mut exit = FileTime::default();
        let mut kernel = FileTime::default();
        let mut user = FileTime::default();
        let ok = unsafe {
            GetProcessTimes(
                handle,
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        if ok != 0 {
            let wall_ns = exit.to_100ns().saturating_sub(creation.to_100ns()) * 100;
            let kernel_ns = kernel.to_100ns() * 100;
            let user_ns = user.to_100ns() * 100;
            Some((wall_ns, user_ns, kernel_ns))
        } else {
            None
        }
    }

    pub fn query_cycles(handle: *mut c_void) -> u64 {
        let mut cycles: u64 = 0;
        let ok = unsafe { QueryProcessCycleTime(handle, &mut cycles) };
        if ok != 0 {
            cycles
        } else {
            0
        }
    }
}

#[cfg(windows)]
pub fn execute_profiled(
    program: &str,
    args: &[String],
    cwd: &Path,
    stdin_data: &str,
    timeout_ms: u64,
    sample_interval_ms: u64,
    max_memory_bytes: Option<u64>,
) -> Result<RunMeasurement, String> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;

    let job = win_ffi::JobHandle::create(max_memory_bytes);

    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if stdin_data.is_empty() {
        cmd.stdin(Stdio::null());
    } else {
        cmd.stdin(Stdio::piped());
    }

    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", program, e))?;

    let raw_handle = child.as_raw_handle();
    let job_assigned = job.as_ref().is_some_and(|j| j.assign(raw_handle));

    let stdin_handle = if !stdin_data.is_empty() {
        let data = stdin_data.as_bytes().to_vec();
        child.stdin.take().map(|mut stdin| {
            thread::spawn(move || {
                let _ = stdin.write_all(&data);
            })
        })
    } else {
        None
    };

    let stdout_thread = child
        .stdout
        .take()
        .map(|out| thread::spawn(move || read_capped(out)));
    let stderr_thread = child
        .stderr
        .take()
        .map(|err| thread::spawn(move || read_capped(err)));

    let handle_addr = raw_handle as usize;
    let done = Arc::new(AtomicBool::new(false));
    let done_clone = Arc::clone(&done);
    let interval = Duration::from_millis(sample_interval_ms.max(2));

    let sampler_thread = thread::spawn(move || {
        let mut samples = Vec::new();
        while !done_clone.load(Ordering::Relaxed) {
            if samples.len() < MAX_MEMORY_SAMPLES {
                if let Some(pmc) = win_ffi::query_memory(handle_addr as *mut c_void) {
                    samples.push(MemorySample {
                        time_ms: start.elapsed().as_secs_f64() * 1000.0,
                        rss_bytes: pmc.working_set_size as u64,
                    });
                }
            }
            thread::sleep(interval);
        }
        samples
    });

    let wait_ms = timeout_ms.min(u32::MAX as u64 - 1) as u32;
    let wait_res = unsafe { win_ffi::WaitForSingleObject(raw_handle, wait_ms) };
    let wall_time_ns = start.elapsed().as_nanos() as u64;
    let timed_out = wait_res == win_ffi::WAIT_TIMEOUT;

    if timed_out {
        let _ = child.kill();
    }

    done.store(true, Ordering::SeqCst);
    let mut timeline = sampler_thread.join().unwrap_or_default();

    let status = child
        .wait()
        .map_err(|e| format!("Failed waiting for '{}': {}", program, e))?;

    let pmc = win_ffi::query_memory(child.as_raw_handle());
    let times = win_ffi::query_times(child.as_raw_handle());
    let cpu_cycles = win_ffi::query_cycles(child.as_raw_handle());
    let peak_job_memory_bytes = if job_assigned {
        job.as_ref().and_then(|j| j.query_peak_memory()).unwrap_or(0)
    } else {
        0
    };

    if let Some(h) = stdin_handle {
        let _ = h.join();
    }
    let stdout = stdout_thread
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_thread
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let (peak_rss_bytes, peak_commit_bytes, page_faults) = match pmc {
        Some(m) => (
            m.peak_working_set_size as u64,
            m.peak_pagefile_usage as u64,
            m.page_fault_count as u64,
        ),
        None => (0, 0, 0),
    };

    let effective_job_mem = peak_job_memory_bytes.max(peak_commit_bytes);
    let exit_code = status.code().unwrap_or(-1);
    let oom_killed = match max_memory_bytes {
        Some(limit) if limit > 0 && exit_code != 0 => {
            effective_job_mem >= (limit.saturating_mul(90) / 100)
                || stderr.to_lowercase().contains("memory")
                || stderr.to_lowercase().contains("alloc")
        }
        _ => false,
    };

    if timeline.is_empty() && peak_rss_bytes > 0 {
        timeline.push(MemorySample {
            time_ms: 0.0,
            rss_bytes: peak_rss_bytes,
        });
        timeline.push(MemorySample {
            time_ms: wall_time_ns as f64 / 1_000_000.0,
            rss_bytes: peak_rss_bytes,
        });
    }

    let (os_wall_time_ns, user_cpu_ns, kernel_cpu_ns) = match times {
        Some((w, u, k)) => (if w > 0 { Some(w) } else { None }, u, k),
        None => (None, 0, 0),
    };

    Ok(RunMeasurement {
        wall_time_ns,
        os_wall_time_ns,
        user_cpu_ns,
        kernel_cpu_ns,
        cpu_cycles,
        peak_rss_bytes,
        peak_commit_bytes,
        peak_job_memory_bytes: effective_job_mem,
        page_faults,
        exit_code,
        timed_out,
        oom_killed,
        is_outlier: false,
        stdout,
        stderr,
        memory_timeline: timeline,
    })
}

#[cfg(unix)]
mod unix_ffi {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct Timeval {
        pub tv_sec: isize,
        #[cfg(target_os = "macos")]
        pub tv_usec: i32,
        #[cfg(not(target_os = "macos"))]
        pub tv_usec: isize,
    }

    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    pub struct Rusage {
        pub ru_utime: Timeval,
        pub ru_stime: Timeval,
        pub ru_maxrss: isize,
        pub ru_ixrss: isize,
        pub ru_idrss: isize,
        pub ru_isrss: isize,
        pub ru_minflt: isize,
        pub ru_majflt: isize,
        pub ru_nswap: isize,
        pub ru_inblock: isize,
        pub ru_oublock: isize,
        pub ru_msgsnd: isize,
        pub ru_msgrcv: isize,
        pub ru_nsignals: isize,
        pub ru_nvcsw: isize,
        pub ru_nivcsw: isize,
    }

    #[cfg(target_os = "linux")]
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct Rlimit {
        pub rlim_cur: u64,
        pub rlim_max: u64,
    }

    #[cfg(target_os = "linux")]
    pub const RLIMIT_AS: i32 = 9;

    unsafe extern "C" {
        pub fn wait4(pid: i32, status: *mut i32, options: i32, rusage: *mut Rusage) -> i32;
        pub fn kill(pid: i32, sig: i32) -> i32;
        #[cfg(target_os = "linux")]
        pub fn setrlimit(resource: i32, rlim: *const Rlimit) -> i32;
    }

    pub fn read_proc_rss(pid: u32) -> Option<u64> {
        let path = format!("/proc/{}/status", pid);
        let text = std::fs::read_to_string(path).ok()?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb * 1024);
            }
        }
        None
    }
}

#[cfg(unix)]
pub fn execute_profiled(
    program: &str,
    args: &[String],
    cwd: &Path,
    stdin_data: &str,
    timeout_ms: u64,
    sample_interval_ms: u64,
    max_memory_bytes: Option<u64>,
) -> Result<RunMeasurement, String> {
    use std::sync::{Condvar, Mutex};

    let mut cmd = Command::new(program);
    cmd.args(args)
        .current_dir(cwd)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(target_os = "linux")]
    if let Some(limit) = max_memory_bytes {
        if limit > 0 {
            use std::os::unix::process::CommandExt;
            unsafe {
                cmd.pre_exec(move || {
                    let rl = unix_ffi::Rlimit {
                        rlim_cur: limit,
                        rlim_max: limit,
                    };
                    unix_ffi::setrlimit(unix_ffi::RLIMIT_AS, &rl);
                    Ok(())
                });
            }
        }
    }

    if stdin_data.is_empty() {
        cmd.stdin(Stdio::null());
    } else {
        cmd.stdin(Stdio::piped());
    }

    let start = Instant::now();
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", program, e))?;
    let pid = child.id();

    let stdin_handle = if !stdin_data.is_empty() {
        let data = stdin_data.as_bytes().to_vec();
        child.stdin.take().map(|mut stdin| {
            thread::spawn(move || {
                let _ = stdin.write_all(&data);
            })
        })
    } else {
        None
    };

    let stdout_thread = child
        .stdout
        .take()
        .map(|out| thread::spawn(move || read_capped(out)));
    let stderr_thread = child
        .stderr
        .take()
        .map(|err| thread::spawn(move || read_capped(err)));

    let done = Arc::new(AtomicBool::new(false));
    let done_sampler = Arc::clone(&done);
    let interval = Duration::from_millis(sample_interval_ms.max(2));
    let sampler_thread = thread::spawn(move || {
        let mut samples = Vec::new();
        while !done_sampler.load(Ordering::Relaxed) {
            if samples.len() < MAX_MEMORY_SAMPLES {
                if let Some(rss) = unix_ffi::read_proc_rss(pid) {
                    samples.push(MemorySample {
                        time_ms: start.elapsed().as_secs_f64() * 1000.0,
                        rss_bytes: rss,
                    });
                }
            }
            thread::sleep(interval);
        }
        samples
    });

    // Watchdog thread for timeout without polling jitter
    let pair = Arc::new((Mutex::new(false), Condvar::new()));
    let pair_clone = Arc::clone(&pair);
    let timed_out_flag = Arc::new(AtomicBool::new(false));
    let timed_out_clone = Arc::clone(&timed_out_flag);
    let watchdog = thread::spawn(move || {
        let (lock, cvar) = &*pair_clone;
        let guard = lock.lock().unwrap();
        let (guard, wait_res) = cvar
            .wait_timeout(guard, Duration::from_millis(timeout_ms))
            .unwrap();
        if !*guard && wait_res.timed_out() {
            timed_out_clone.store(true, Ordering::SeqCst);
            unsafe {
                unix_ffi::kill(pid as i32, 9);
            }
        }
    });

    let mut raw_status: i32 = 0;
    let mut rusage = unix_ffi::Rusage::default();
    unsafe {
        unix_ffi::wait4(pid as i32, &mut raw_status, 0, &mut rusage);
    }
    let wall_time_ns = start.elapsed().as_nanos() as u64;

    {
        let (lock, cvar) = &*pair;
        let mut finished = lock.lock().unwrap();
        *finished = true;
        cvar.notify_all();
    }
    done.store(true, Ordering::SeqCst);
    let _ = watchdog.join();
    let mut timeline = sampler_thread.join().unwrap_or_default();

    if let Some(h) = stdin_handle {
        let _ = h.join();
    }
    let stdout = stdout_thread
        .and_then(|h| h.join().ok())
        .unwrap_or_default();
    let stderr = stderr_thread
        .and_then(|h| h.join().ok())
        .unwrap_or_default();

    let timed_out = timed_out_flag.load(Ordering::SeqCst);
    let exit_code = if (raw_status & 0x7f) == 0 {
        (raw_status >> 8) & 0xff
    } else {
        -(raw_status & 0x7f)
    };

    let peak_rss_bytes = if rusage.ru_maxrss > 0 {
        #[cfg(target_os = "macos")]
        {
            rusage.ru_maxrss as u64
        }
        #[cfg(not(target_os = "macos"))]
        {
            (rusage.ru_maxrss as u64) * 1024
        }
    } else {
        0
    };

    let oom_killed = match max_memory_bytes {
        Some(limit) if limit > 0 && exit_code != 0 => {
            exit_code == -9
                || peak_rss_bytes >= (limit.saturating_mul(90) / 100)
                || stderr.to_lowercase().contains("memory")
        }
        _ => false,
    };

    if timeline.is_empty() && peak_rss_bytes > 0 {
        timeline.push(MemorySample {
            time_ms: 0.0,
            rss_bytes: peak_rss_bytes,
        });
        timeline.push(MemorySample {
            time_ms: wall_time_ns as f64 / 1_000_000.0,
            rss_bytes: peak_rss_bytes,
        });
    }

    let user_cpu_ns = (rusage.ru_utime.tv_sec.max(0) as u64) * 1_000_000_000
        + (rusage.ru_utime.tv_usec.max(0) as u64) * 1_000;
    let kernel_cpu_ns = (rusage.ru_stime.tv_sec.max(0) as u64) * 1_000_000_000
        + (rusage.ru_stime.tv_usec.max(0) as u64) * 1_000;
    let page_faults = (rusage.ru_minflt.max(0) + rusage.ru_majflt.max(0)) as u64;

    Ok(RunMeasurement {
        wall_time_ns,
        os_wall_time_ns: None,
        user_cpu_ns,
        kernel_cpu_ns,
        cpu_cycles: 0,
        peak_rss_bytes,
        peak_commit_bytes: peak_rss_bytes,
        peak_job_memory_bytes: peak_rss_bytes,
        page_faults,
        exit_code,
        timed_out,
        oom_killed,
        is_outlier: false,
        stdout,
        stderr,
        memory_timeline: timeline,
    })
}

#[cfg(all(test, windows))]
mod tests {
    use super::win_ffi::*;

    #[test]
    fn win32_job_struct_layout_and_creation() {
        #[cfg(target_pointer_width = "64")]
        assert_eq!(
            std::mem::size_of::<JobObjectExtendedLimitInformation>(),
            144
        );
        let job = JobHandle::create(Some(512 * 1024 * 1024));
        assert!(job.is_some(), "CreateJobObjectW should succeed");
        let peak = job.unwrap().query_peak_memory();
        assert!(peak.is_some(), "QueryInformationJobObject should succeed");
    }
}
