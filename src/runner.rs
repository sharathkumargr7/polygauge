use crate::config::{self, LanguageConfig};
use crate::json::JsonValue;
use crate::profiler::{self, MemorySample, RunMeasurement};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct BenchmarkTarget {
    pub lang_id: String,
    pub label: String,
    pub code: String,
    pub use_docker: bool,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct BenchmarkOptions {
    pub warmup_runs: usize,
    pub measured_runs: usize,
    pub timeout_ms: u64,
    pub stdin_data: String,
    pub sample_interval_ms: u64,
}

impl Default for BenchmarkOptions {
    fn default() -> Self {
        Self {
            warmup_runs: 1,
            measured_runs: 5,
            timeout_ms: 30_000,
            stdin_data: String::new(),
            sample_interval_ms: 5,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StatsSummary {
    pub min_ms: f64,
    pub median_ms: f64,
    pub mean_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
    pub stddev_ms: f64,
    pub mean_user_cpu_ms: f64,
    pub mean_kernel_cpu_ms: f64,
    pub peak_rss_bytes: u64,
    pub median_rss_bytes: u64,
    pub peak_commit_bytes: u64,
    pub mean_page_faults: f64,
}

impl StatsSummary {
    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert("min_ms".to_string(), JsonValue::from_f64(self.min_ms));
        map.insert("median_ms".to_string(), JsonValue::from_f64(self.median_ms));
        map.insert("mean_ms".to_string(), JsonValue::from_f64(self.mean_ms));
        map.insert("p95_ms".to_string(), JsonValue::from_f64(self.p95_ms));
        map.insert("max_ms".to_string(), JsonValue::from_f64(self.max_ms));
        map.insert("stddev_ms".to_string(), JsonValue::from_f64(self.stddev_ms));
        map.insert(
            "mean_user_cpu_ms".to_string(),
            JsonValue::from_f64(self.mean_user_cpu_ms),
        );
        map.insert(
            "mean_kernel_cpu_ms".to_string(),
            JsonValue::from_f64(self.mean_kernel_cpu_ms),
        );
        map.insert(
            "peak_rss_bytes".to_string(),
            JsonValue::from_u64(self.peak_rss_bytes),
        );
        map.insert(
            "median_rss_bytes".to_string(),
            JsonValue::from_u64(self.median_rss_bytes),
        );
        map.insert(
            "peak_commit_bytes".to_string(),
            JsonValue::from_u64(self.peak_commit_bytes),
        );
        map.insert(
            "mean_page_faults".to_string(),
            JsonValue::from_f64(self.mean_page_faults),
        );
        JsonValue::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct TargetResult {
    pub lang_id: String,
    pub lang_name: String,
    pub label: String,
    pub color: String,
    pub mode: String,
    pub success: bool,
    pub error: Option<String>,
    pub compile_time_ms: Option<f64>,
    pub compile_stderr: String,
    pub runs: Vec<RunMeasurement>,
    pub stats: Option<StatsSummary>,
    pub stdout: String,
    pub stderr: String,
    pub memory_timeline: Vec<MemorySample>,
}

impl TargetResult {
    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert("lang_id".to_string(), JsonValue::from_str(&self.lang_id));
        map.insert(
            "lang_name".to_string(),
            JsonValue::from_str(&self.lang_name),
        );
        map.insert("label".to_string(), JsonValue::from_str(&self.label));
        map.insert("color".to_string(), JsonValue::from_str(&self.color));
        map.insert("mode".to_string(), JsonValue::from_str(&self.mode));
        map.insert("success".to_string(), JsonValue::Bool(self.success));
        map.insert(
            "error".to_string(),
            match &self.error {
                Some(e) => JsonValue::from_str(e),
                None => JsonValue::Null,
            },
        );
        map.insert(
            "compile_time_ms".to_string(),
            match self.compile_time_ms {
                Some(ms) => JsonValue::from_f64(ms),
                None => JsonValue::Null,
            },
        );
        map.insert(
            "compile_stderr".to_string(),
            JsonValue::from_str(&self.compile_stderr),
        );
        map.insert(
            "runs".to_string(),
            JsonValue::Array(self.runs.iter().map(|r| r.to_json()).collect()),
        );
        map.insert(
            "stats".to_string(),
            match &self.stats {
                Some(s) => s.to_json(),
                None => JsonValue::Null,
            },
        );
        map.insert("stdout".to_string(), JsonValue::from_str(&self.stdout));
        map.insert("stderr".to_string(), JsonValue::from_str(&self.stderr));
        map.insert(
            "memory_timeline".to_string(),
            JsonValue::Array(self.memory_timeline.iter().map(|s| s.to_json()).collect()),
        );
        JsonValue::Object(map)
    }
}

#[derive(Debug, Clone)]
pub struct SuiteResult {
    pub id: String,
    pub timestamp_unix: u64,
    pub warmup_runs: usize,
    pub measured_runs: usize,
    pub results: Vec<TargetResult>,
}

impl SuiteResult {
    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert("id".to_string(), JsonValue::from_str(&self.id));
        map.insert(
            "timestamp_unix".to_string(),
            JsonValue::from_u64(self.timestamp_unix),
        );
        map.insert(
            "warmup_runs".to_string(),
            JsonValue::from_u64(self.warmup_runs as u64),
        );
        map.insert(
            "measured_runs".to_string(),
            JsonValue::from_u64(self.measured_runs as u64),
        );
        map.insert(
            "results".to_string(),
            JsonValue::Array(self.results.iter().map(|r| r.to_json()).collect()),
        );
        JsonValue::Object(map)
    }
}

struct TempWorkspace {
    dir: PathBuf,
}

impl TempWorkspace {
    fn create() -> Result<Self, String> {
        let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let ts = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("polygauge_{}_{}_{}", pid, ts, seq));
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create temp directory {}: {}", dir.display(), e))?;
        Ok(Self { dir })
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn detect_java_classname(code: &str) -> String {
    for line in code.lines() {
        let trimmed = line.trim();
        for prefix in ["public class ", "class "] {
            if let Some(rest) = trimmed.strip_prefix(prefix) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                    .collect();
                if !name.is_empty() {
                    return name;
                }
            }
        }
    }
    "Main".to_string()
}

fn substitute_template(
    template: &str,
    source: &str,
    output: &str,
    dir: &str,
    classname: &str,
) -> Vec<String> {
    let raw_parts = config::split_command_args(template);
    raw_parts
        .into_iter()
        .map(|part| {
            part.replace("{source}", source)
                .replace("{output}", output)
                .replace("{dir}", dir)
                .replace("{classname}", classname)
        })
        .collect()
}

fn resolve_python_executable(parts: &mut Vec<String>) {
    if parts.is_empty() || parts[0] != "python" {
        return;
    }
    if config::run_version_probe("python --version").is_some() {
        return;
    }
    if config::run_version_probe("python3 --version").is_some() {
        parts[0] = "python3".to_string();
    } else if config::run_version_probe("py -3 --version").is_some() {
        parts[0] = "py".to_string();
        parts.insert(1, "-3".to_string());
    }
}

fn compute_stats(runs: &[RunMeasurement]) -> StatsSummary {
    let mut times_ms: Vec<f64> = runs
        .iter()
        .map(|r| r.wall_time_ns as f64 / 1_000_000.0)
        .collect();
    times_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let n = times_ms.len().max(1);
    let min_ms = *times_ms.first().unwrap_or(&0.0);
    let max_ms = *times_ms.last().unwrap_or(&0.0);
    let median_ms = if n % 2 == 1 {
        times_ms[n / 2]
    } else {
        (times_ms[n / 2 - 1] + times_ms[n / 2]) / 2.0
    };
    let sum: f64 = times_ms.iter().sum();
    let mean_ms = sum / n as f64;
    let p95_idx = (((n - 1) as f64) * 0.95).round() as usize;
    let p95_ms = times_ms[p95_idx.min(n - 1)];
    let variance = times_ms
        .iter()
        .map(|&t| {
            let d = t - mean_ms;
            d * d
        })
        .sum::<f64>()
        / n as f64;
    let stddev_ms = variance.sqrt();

    let mean_user_cpu_ms = runs
        .iter()
        .map(|r| r.user_cpu_ns as f64 / 1_000_000.0)
        .sum::<f64>()
        / n as f64;
    let mean_kernel_cpu_ms = runs
        .iter()
        .map(|r| r.kernel_cpu_ns as f64 / 1_000_000.0)
        .sum::<f64>()
        / n as f64;

    let mut rss_vals: Vec<u64> = runs.iter().map(|r| r.peak_rss_bytes).collect();
    rss_vals.sort_unstable();
    let peak_rss_bytes = *rss_vals.last().unwrap_or(&0);
    let median_rss_bytes = if n % 2 == 1 {
        rss_vals[n / 2]
    } else {
        (rss_vals[n / 2 - 1] + rss_vals[n / 2]) / 2
    };
    let peak_commit_bytes = runs.iter().map(|r| r.peak_commit_bytes).max().unwrap_or(0);
    let mean_page_faults =
        runs.iter().map(|r| r.page_faults as f64).sum::<f64>() / n as f64;

    StatsSummary {
        min_ms,
        median_ms,
        mean_ms,
        p95_ms,
        max_ms,
        stddev_ms,
        mean_user_cpu_ms,
        mean_kernel_cpu_ms,
        peak_rss_bytes,
        median_rss_bytes,
        peak_commit_bytes,
        mean_page_faults,
    }
}

fn select_median_timeline(runs: &[RunMeasurement], median_ms: f64) -> Vec<MemorySample> {
    runs.iter()
        .min_by(|a, b| {
            let da = ((a.wall_time_ns as f64 / 1_000_000.0) - median_ms).abs();
            let db = ((b.wall_time_ns as f64 / 1_000_000.0) - median_ms).abs();
            da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|r| r.memory_timeline.clone())
        .unwrap_or_default()
}

pub fn run_suite(
    targets: &[BenchmarkTarget],
    langs: &[LanguageConfig],
    opts: &BenchmarkOptions,
) -> SuiteResult {
    let ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let id = format!("bench_{}_{}", ts, seq);

    let mut results = Vec::with_capacity(targets.len());
    for target in targets {
        let res = run_single_target(target, langs, opts);
        results.push(res);
    }

    SuiteResult {
        id,
        timestamp_unix: ts,
        warmup_runs: opts.warmup_runs,
        measured_runs: opts.measured_runs,
        results,
    }
}

pub fn run_single_target(
    target: &BenchmarkTarget,
    langs: &[LanguageConfig],
    opts: &BenchmarkOptions,
) -> TargetResult {
    let cfg = match config::find_by_id(langs, &target.lang_id) {
        Some(c) => c,
        None => {
            return TargetResult {
                lang_id: target.lang_id.clone(),
                lang_name: target.lang_id.clone(),
                label: target.label.clone(),
                color: "#94a3b8".to_string(),
                mode: if target.use_docker {
                    "docker".to_string()
                } else {
                    "local".to_string()
                },
                success: false,
                error: Some(format!(
                    "Unknown language '{}'. Add it in languages.json or the Language Manager.",
                    target.lang_id
                )),
                compile_time_ms: None,
                compile_stderr: String::new(),
                runs: Vec::new(),
                stats: None,
                stdout: String::new(),
                stderr: String::new(),
                memory_timeline: Vec::new(),
            };
        }
    };

    let label = if target.label.trim().is_empty() {
        cfg.name.clone()
    } else {
        target.label.clone()
    };

    if target.use_docker {
        return run_docker_target(cfg, &label, target, opts);
    }

    run_local_target(cfg, &label, target, opts)
}

fn make_error_result(
    cfg: &LanguageConfig,
    label: &str,
    mode: &str,
    err: String,
    compile_time_ms: Option<f64>,
    compile_stderr: String,
) -> TargetResult {
    TargetResult {
        lang_id: cfg.id.clone(),
        lang_name: cfg.name.clone(),
        label: label.to_string(),
        color: cfg.color.clone(),
        mode: mode.to_string(),
        success: false,
        error: Some(err),
        compile_time_ms,
        compile_stderr,
        runs: Vec::new(),
        stats: None,
        stdout: String::new(),
        stderr: String::new(),
        memory_timeline: Vec::new(),
    }
}

fn run_local_target(
    cfg: &LanguageConfig,
    label: &str,
    target: &BenchmarkTarget,
    opts: &BenchmarkOptions,
) -> TargetResult {
    let ws = match TempWorkspace::create() {
        Ok(w) => w,
        Err(e) => return make_error_result(cfg, label, "local", e, None, String::new()),
    };

    let classname = if cfg.extension.eq_ignore_ascii_case("java") {
        detect_java_classname(&target.code)
    } else {
        "main".to_string()
    };

    let source_filename = format!("{}.{}", classname, cfg.extension);
    let source_path = ws.dir.join(&source_filename);
    if let Err(e) = fs::write(&source_path, &target.code) {
        return make_error_result(
            cfg,
            label,
            "local",
            format!("Failed to write source file: {}", e),
            None,
            String::new(),
        );
    }

    let output_name = if cfg!(windows) && !cfg.compile_cmd.contains("{output}.") {
        "program.exe"
    } else {
        "program"
    };
    let output_path = ws.dir.join(output_name);

    let source_str = source_path.to_string_lossy().to_string();
    let output_str = output_path.to_string_lossy().to_string();
    let dir_str = ws.dir.to_string_lossy().to_string();

    let mut compile_time_ms: Option<f64> = None;
    let mut compile_stderr = String::new();

    if !cfg.compile_cmd.trim().is_empty() {
        let mut comp_parts = substitute_template(
            &cfg.compile_cmd,
            &source_str,
            &output_str,
            &dir_str,
            &classname,
        );
        if comp_parts.is_empty() {
            return make_error_result(
                cfg,
                label,
                "local",
                "Empty compile_cmd".to_string(),
                None,
                String::new(),
            );
        }
        resolve_python_executable(&mut comp_parts);
        let comp_prog = comp_parts[0].clone();
        let comp_args = comp_parts[1..].to_vec();

        let comp_start = Instant::now();
        match profiler::execute_profiled(&comp_prog, &comp_args, &ws.dir, "", opts.timeout_ms, 50) {
            Ok(m) => {
                let c_ms = comp_start.elapsed().as_secs_f64() * 1000.0;
                compile_time_ms = Some(c_ms);
                compile_stderr = if m.stderr.trim().is_empty() {
                    m.stdout.clone()
                } else {
                    m.stderr.clone()
                };
                if m.timed_out {
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        format!("Compilation timed out after {} ms", opts.timeout_ms),
                        compile_time_ms,
                        compile_stderr,
                    );
                }
                if m.exit_code != 0 {
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        format!("Compilation failed (exit code {})", m.exit_code),
                        compile_time_ms,
                        compile_stderr,
                    );
                }
            }
            Err(e) => {
                return make_error_result(
                    cfg,
                    label,
                    "local",
                    format!(
                        "Compiler '{}' failed: {}. Ensure it is installed or switch to Docker mode.",
                        comp_prog, e
                    ),
                    None,
                    String::new(),
                );
            }
        }
    }

    let mut run_parts = substitute_template(
        &cfg.run_cmd,
        &source_str,
        &output_str,
        &dir_str,
        &classname,
    );
    if run_parts.is_empty() {
        return make_error_result(
            cfg,
            label,
            "local",
            "Empty run_cmd".to_string(),
            compile_time_ms,
            compile_stderr,
        );
    }
    resolve_python_executable(&mut run_parts);
    run_parts.extend(target.extra_args.iter().cloned());

    let run_prog = run_parts[0].clone();
    let run_args = run_parts[1..].to_vec();

    // Warmup iterations
    for _ in 0..opts.warmup_runs {
        match profiler::execute_profiled(
            &run_prog,
            &run_args,
            &ws.dir,
            &opts.stdin_data,
            opts.timeout_ms,
            opts.sample_interval_ms,
        ) {
            Ok(m) => {
                if m.timed_out {
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        format!("Warmup timed out after {} ms", opts.timeout_ms),
                        compile_time_ms,
                        compile_stderr,
                    );
                }
                if m.exit_code != 0 {
                    let detail = if m.stderr.trim().is_empty() {
                        format!("Warmup exited with code {}", m.exit_code)
                    } else {
                        format!(
                            "Warmup exited with code {}: {}",
                            m.exit_code,
                            m.stderr.trim()
                        )
                    };
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        detail,
                        compile_time_ms,
                        compile_stderr,
                    );
                }
            }
            Err(e) => {
                return make_error_result(
                    cfg,
                    label,
                    "local",
                    format!(
                        "Runtime '{}' failed: {}. Ensure it is installed or switch to Docker mode.",
                        run_prog, e
                    ),
                    compile_time_ms,
                    compile_stderr,
                );
            }
        }
    }

    // Measured iterations
    let count = opts.measured_runs.max(1);
    let mut measurements = Vec::with_capacity(count);
    for idx in 0..count {
        match profiler::execute_profiled(
            &run_prog,
            &run_args,
            &ws.dir,
            &opts.stdin_data,
            opts.timeout_ms,
            opts.sample_interval_ms,
        ) {
            Ok(m) => {
                if m.timed_out {
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        format!("Run {} timed out after {} ms", idx + 1, opts.timeout_ms),
                        compile_time_ms,
                        compile_stderr,
                    );
                }
                if m.exit_code != 0 {
                    let detail = if m.stderr.trim().is_empty() {
                        format!("Run {} exited with code {}", idx + 1, m.exit_code)
                    } else {
                        format!(
                            "Run {} exited with code {}: {}",
                            idx + 1,
                            m.exit_code,
                            m.stderr.trim()
                        )
                    };
                    return make_error_result(
                        cfg,
                        label,
                        "local",
                        detail,
                        compile_time_ms,
                        compile_stderr,
                    );
                }
                measurements.push(m);
            }
            Err(e) => {
                return make_error_result(
                    cfg,
                    label,
                    "local",
                    format!("Execution failed on run {}: {}", idx + 1, e),
                    compile_time_ms,
                    compile_stderr,
                );
            }
        }
    }

    let stats = compute_stats(&measurements);
    let timeline = select_median_timeline(&measurements, stats.median_ms);
    let last = measurements.last();
    let stdout = last.map(|m| m.stdout.clone()).unwrap_or_default();
    let stderr = last.map(|m| m.stderr.clone()).unwrap_or_default();

    TargetResult {
        lang_id: cfg.id.clone(),
        lang_name: cfg.name.clone(),
        label: label.to_string(),
        color: cfg.color.clone(),
        mode: "local".to_string(),
        success: true,
        error: None,
        compile_time_ms,
        compile_stderr,
        runs: measurements,
        stats: Some(stats),
        stdout,
        stderr,
        memory_timeline: timeline,
    }
}

fn quote_posix_shell(arg: &str) -> String {
    let escaped = arg.replace('\'', "'\\''");
    format!("'{}'", escaped)
}

fn run_docker_target(
    cfg: &LanguageConfig,
    label: &str,
    target: &BenchmarkTarget,
    opts: &BenchmarkOptions,
) -> TargetResult {
    if cfg.docker_image.trim().is_empty() {
        return make_error_result(
            cfg,
            label,
            "docker",
            format!("No docker_image configured for '{}'", cfg.name),
            None,
            String::new(),
        );
    }

    let ws = match TempWorkspace::create() {
        Ok(w) => w,
        Err(e) => return make_error_result(cfg, label, "docker", e, None, String::new()),
    };

    let classname = if cfg.extension.eq_ignore_ascii_case("java") {
        detect_java_classname(&target.code)
    } else {
        "main".to_string()
    };

    let source_filename = format!("{}.{}", classname, cfg.extension);
    let source_path = ws.dir.join(&source_filename);
    if let Err(e) = fs::write(&source_path, &target.code) {
        return make_error_result(
            cfg,
            label,
            "docker",
            format!("Failed to write source file: {}", e),
            None,
            String::new(),
        );
    }

    let container_source = format!("/work/{}", source_filename);
    let container_output = "/work/program";
    let container_dir = "/work";
    let mount_spec = format!("{}:/work", ws.dir.to_string_lossy());

    let mut compile_time_ms: Option<f64> = None;
    let mut compile_stderr = String::new();

    if !cfg.compile_cmd.trim().is_empty() {
        let comp_parts = substitute_template(
            &cfg.compile_cmd,
            &container_source,
            container_output,
            container_dir,
            &classname,
        );
        let shell_cmd = comp_parts
            .iter()
            .map(|p| quote_posix_shell(p))
            .collect::<Vec<_>>()
            .join(" ");

        let docker_args = vec![
            "run".to_string(),
            "--rm".to_string(),
            "--network".to_string(),
            "none".to_string(),
            "--memory".to_string(),
            "1024m".to_string(),
            "-v".to_string(),
            mount_spec.clone(),
            "-w".to_string(),
            "/work".to_string(),
            cfg.docker_image.clone(),
            "sh".to_string(),
            "-c".to_string(),
            shell_cmd,
        ];

        let comp_start = Instant::now();
        match profiler::execute_profiled("docker", &docker_args, &ws.dir, "", opts.timeout_ms, 50) {
            Ok(m) => {
                compile_time_ms = Some(comp_start.elapsed().as_secs_f64() * 1000.0);
                compile_stderr = if m.stderr.trim().is_empty() {
                    m.stdout.clone()
                } else {
                    m.stderr.clone()
                };
                if m.timed_out || m.exit_code != 0 {
                    return make_error_result(
                        cfg,
                        label,
                        "docker",
                        format!("Docker compilation failed (exit code {})", m.exit_code),
                        compile_time_ms,
                        compile_stderr,
                    );
                }
            }
            Err(e) => {
                return make_error_result(
                    cfg,
                    label,
                    "docker",
                    format!("Docker failed to start: {}", e),
                    None,
                    String::new(),
                );
            }
        }
    }

    let mut run_parts = substitute_template(
        &cfg.run_cmd,
        &container_source,
        container_output,
        container_dir,
        &classname,
    );
    run_parts.extend(target.extra_args.iter().cloned());
    let run_shell_cmd = run_parts
        .iter()
        .map(|p| quote_posix_shell(p))
        .collect::<Vec<_>>()
        .join(" ");

    // Write stdin file inside mounted directory if needed so inside-container runs can reuse it cleanly
    let stdin_redirect = if !opts.stdin_data.is_empty() {
        let _ = fs::write(ws.dir.join("_stdin.txt"), &opts.stdin_data);
        " < /work/_stdin.txt"
    } else {
        ""
    };

    // Single container run executes warmup + measured runs inside the container
    // so docker container startup time does not distort benchmark measurements.
    let count = opts.measured_runs.max(1);
    let script = format!(
        "set -e\n\
         HAS_GNU_TIME=0\n\
         if /usr/bin/time -f \"\" true >/dev/null 2>&1; then\n\
           HAS_GNU_TIME=1\n\
         fi\n\
         now_ns() {{\n\
           d=$(date +%s%N 2>/dev/null || echo x)\n\
           case \"$d\" in\n\
             *[!0-9]*|\"\") awk '{{printf \"%.0f\\n\", $1 * 1000000000}}' /proc/uptime 2>/dev/null || echo 0 ;;\n\
             *) echo \"$d\" ;;\n\
           esac\n\
         }}\n\
         i=0\n\
         while [ $i -lt {warmup} ]; do\n\
           {cmd}{stdin} >/dev/null 2>&1\n\
           i=$((i + 1))\n\
         done\n\
         i=0\n\
         while [ $i -lt {runs} ]; do\n\
           t0=$(now_ns)\n\
           if [ \"$HAS_GNU_TIME\" = \"1\" ]; then\n\
             /usr/bin/time -f \"__PG_TIME__ %M %U %S\" -o /work/_metrics.txt {cmd}{stdin} > /work/_out.txt 2> /work/_err.txt\n\
           else\n\
             {cmd}{stdin} > /work/_out.txt 2> /work/_err.txt\n\
             echo \"__PG_TIME__ 0 0 0\" > /work/_metrics.txt\n\
           fi\n\
           t1=$(now_ns)\n\
           echo \"__PG_RUN__ $t0 $t1 $(cat /work/_metrics.txt)\"\n\
           i=$((i + 1))\n\
         done\n",
        warmup = opts.warmup_runs,
        runs = count,
        cmd = run_shell_cmd,
        stdin = stdin_redirect
    );

    let docker_args = vec![
        "run".to_string(),
        "--rm".to_string(),
        "--network".to_string(),
        "none".to_string(),
        "--memory".to_string(),
        "1024m".to_string(),
        "-v".to_string(),
        mount_spec,
        "-w".to_string(),
        "/work".to_string(),
        cfg.docker_image.clone(),
        "sh".to_string(),
        "-c".to_string(),
        script,
    ];

    let total_timeout = opts.timeout_ms.saturating_mul((opts.warmup_runs + count + 1) as u64);
    let m = match profiler::execute_profiled("docker", &docker_args, &ws.dir, "", total_timeout, 50)
    {
        Ok(m) => m,
        Err(e) => {
            return make_error_result(
                cfg,
                label,
                "docker",
                format!("Docker execution failed: {}", e),
                compile_time_ms,
                compile_stderr,
            );
        }
    };

    if m.timed_out || m.exit_code != 0 {
        let prog_err = fs::read_to_string(ws.dir.join("_err.txt")).unwrap_or_default();
        let detail = if !prog_err.trim().is_empty() {
            prog_err
        } else if !m.stderr.trim().is_empty() {
            m.stderr
        } else {
            format!("Docker run failed (exit code {})", m.exit_code)
        };
        return make_error_result(
            cfg,
            label,
            "docker",
            detail,
            compile_time_ms,
            compile_stderr,
        );
    }

    let stdout = fs::read_to_string(ws.dir.join("_out.txt")).unwrap_or_default();
    let stderr = fs::read_to_string(ws.dir.join("_err.txt")).unwrap_or_default();

    let mut measurements = Vec::new();
    for line in m.stdout.lines() {
        if let Some(rest) = line.strip_prefix("__PG_RUN__ ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            // Expected: t0 t1 __PG_TIME__ rss_kb user_s sys_s
            if parts.len() >= 6 {
                let t0: u64 = parts[0].parse().unwrap_or(0);
                let t1: u64 = parts[1].parse().unwrap_or(0);
                let wall_ns = if t1 > t0 { t1 - t0 } else { m.wall_time_ns / count as u64 };
                let rss_kb: u64 = parts[3].parse().unwrap_or(0);
                let user_s: f64 = parts[4].parse().unwrap_or(0.0);
                let sys_s: f64 = parts[5].parse().unwrap_or(0.0);
                let rss_bytes = rss_kb * 1024;
                measurements.push(RunMeasurement {
                    wall_time_ns: wall_ns,
                    os_wall_time_ns: None,
                    user_cpu_ns: (user_s * 1_000_000_000.0) as u64,
                    kernel_cpu_ns: (sys_s * 1_000_000_000.0) as u64,
                    peak_rss_bytes: rss_bytes,
                    peak_commit_bytes: rss_bytes,
                    page_faults: 0,
                    exit_code: 0,
                    timed_out: false,
                    stdout: stdout.clone(),
                    stderr: stderr.clone(),
                    memory_timeline: vec![
                        MemorySample {
                            time_ms: 0.0,
                            rss_bytes,
                        },
                        MemorySample {
                            time_ms: wall_ns as f64 / 1_000_000.0,
                            rss_bytes,
                        },
                    ],
                });
            }
        }
    }

    if measurements.is_empty() {
        measurements.push(RunMeasurement {
            wall_time_ns: m.wall_time_ns,
            os_wall_time_ns: None,
            user_cpu_ns: m.user_cpu_ns,
            kernel_cpu_ns: m.kernel_cpu_ns,
            peak_rss_bytes: m.peak_rss_bytes,
            peak_commit_bytes: m.peak_commit_bytes,
            page_faults: 0,
            exit_code: 0,
            timed_out: false,
            stdout: stdout.clone(),
            stderr: stderr.clone(),
            memory_timeline: m.memory_timeline,
        });
    }

    let stats = compute_stats(&measurements);
    let timeline = select_median_timeline(&measurements, stats.median_ms);

    TargetResult {
        lang_id: cfg.id.clone(),
        lang_name: cfg.name.clone(),
        label: label.to_string(),
        color: cfg.color.clone(),
        mode: "docker".to_string(),
        success: true,
        error: None,
        compile_time_ms,
        compile_stderr,
        runs: measurements,
        stats: Some(stats),
        stdout,
        stderr,
        memory_timeline: timeline,
    }
}

pub fn format_duration_ms(ms: f64) -> String {
    if ms < 1.0 {
        format!("{:.1} us", ms * 1000.0)
    } else if ms < 1000.0 {
        format!("{:.2} ms", ms)
    } else {
        format!("{:.3} s", ms / 1000.0)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_run(wall_ms: f64, rss_bytes: u64) -> RunMeasurement {
        RunMeasurement {
            wall_time_ns: (wall_ms * 1_000_000.0) as u64,
            os_wall_time_ns: None,
            user_cpu_ns: 5_000_000,
            kernel_cpu_ns: 2_000_000,
            peak_rss_bytes: rss_bytes,
            peak_commit_bytes: rss_bytes,
            page_faults: 100,
            exit_code: 0,
            timed_out: false,
            stdout: String::new(),
            stderr: String::new(),
            memory_timeline: Vec::new(),
        }
    }

    #[test]
    fn java_classname_detection() {
        assert_eq!(
            detect_java_classname("import java.util.*;\npublic class SieveDemo {\n}"),
            "SieveDemo"
        );
        assert_eq!(detect_java_classname("class Helper {}"), "Helper");
        assert_eq!(detect_java_classname("// no class here"), "Main");
    }

    #[test]
    fn template_substitution() {
        let parts = substitute_template(
            "java -cp {dir} {classname}",
            "/tmp/Main.java",
            "/tmp/program",
            "/tmp/work dir",
            "Main",
        );
        assert_eq!(parts, vec!["java", "-cp", "/tmp/work dir", "Main"]);
    }

    #[test]
    fn compute_stats_odd_and_even() {
        let runs = vec![
            fake_run(10.0, 1000),
            fake_run(30.0, 3000),
            fake_run(20.0, 2000),
        ];
        let s = compute_stats(&runs);
        assert!((s.min_ms - 10.0).abs() < 1e-6);
        assert!((s.median_ms - 20.0).abs() < 1e-6);
        assert!((s.mean_ms - 20.0).abs() < 1e-6);
        assert!((s.max_ms - 30.0).abs() < 1e-6);
        assert_eq!(s.peak_rss_bytes, 3000);
        assert_eq!(s.median_rss_bytes, 2000);

        let even = vec![fake_run(10.0, 1000), fake_run(20.0, 3000)];
        let se = compute_stats(&even);
        assert!((se.median_ms - 15.0).abs() < 1e-6);
        assert_eq!(se.median_rss_bytes, 2000);
    }

    #[test]
    fn formatting_helpers() {
        assert_eq!(format_duration_ms(0.25), "250.0 us");
        assert_eq!(format_duration_ms(12.345), "12.35 ms");
        assert_eq!(format_duration_ms(1500.0), "1.500 s");
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(2048), "2.0 KB");
        assert_eq!(format_bytes(5 * 1024 * 1024), "5.00 MB");
    }

    #[test]
    fn posix_shell_quoting() {
        assert_eq!(quote_posix_shell("simple"), "'simple'");
        assert_eq!(quote_posix_shell("it's ok"), "'it'\\''s ok'");
    }
}
