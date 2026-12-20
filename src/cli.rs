use crate::config;
use crate::runner::{
    self, BenchmarkOptions, BenchmarkTarget, SuiteResult, TargetResult,
};
use std::fs;
use std::path::Path;

pub fn print_help() {
    println!(
        r#"PolyGauge — Zero-Dependency Polyglot Performance & Memory Studio

USAGE:
  polygauge                                      Start the interactive Web Dashboard (127.0.0.1:8787)
  polygauge serve [--host 127.0.0.1] [--port 8787]
  polygauge run <file1> [file2 ...] [OPTIONS]    Benchmark one or more source files
  polygauge suite <dir> [OPTIONS]                Benchmark all recognized source files in a folder
  polygauge langs                                List all configured languages & detect installed toolchains
  polygauge help                                 Show this help message

OPTIONS (for `run` and `suite`):
  --runs <N>             Measured iterations per target (default: 5)
  --warmup <N>           Warmup iterations before timing (default: 1)
  --timeout <MS>         Per-run timeout in milliseconds (default: 30000)
  --lang <ID>            Override language ID for all input files
  --docker               Execute targets inside Docker containers
  --stdin <FILE>         Feed contents of <FILE> into stdin of each run
  --export <FORMAT>      Export report as: json, csv, or md
  --out <FILE>           Write exported report to <FILE> instead of stdout

EXAMPLES:
  polygauge serve --port 8787
  polygauge run examples/prime_sieve/sieve.c examples/prime_sieve/sieve.py --runs 10
  polygauge suite examples/prime_sieve --runs 5 --export md --out report.md
  polygauge langs
"#
    );
}

pub fn cmd_langs() {
    let path = config::languages_file_path();
    let langs = config::load_languages(&path);
    println!("Scanning {} configured languages...\n", langs.len());
    let (statuses, docker_ver) = config::detect_all_languages(&langs);

    match docker_ver {
        Some(ref v) => println!("Docker: AVAILABLE ({})", v),
        None => println!("Docker: NOT FOUND (local mode only)"),
    }
    println!("Config: {}\n", path.display());

    println!(
        "{:<14} {:<26} {:<8} {:<11} {:<10} VERSION",
        "ID", "LANGUAGE", "EXT", "LOCAL", "DOCKER"
    );
    println!("{}", "-".repeat(96));

    let mut installed_count = 0usize;
    for st in &statuses {
        if st.installed {
            installed_count += 1;
        }
        let local_str = if st.installed { "OK" } else { "missing" };
        let docker_str = if st.docker_available && !st.config.docker_image.is_empty() {
            "ready"
        } else if !st.config.docker_image.is_empty() {
            "img set"
        } else {
            "-"
        };
        let ver_short: String = st.version.chars().take(36).collect();
        println!(
            "{:<14} {:<26} .{:<7} {:<11} {:<10} {}",
            st.config.id, st.config.name, st.config.extension, local_str, docker_str, ver_short
        );
    }

    println!(
        "\nSummary: {}/{} languages installed locally. Add any language in languages.json or via the Web UI.",
        installed_count,
        statuses.len()
    );
}

struct CliRunFlags {
    files: Vec<String>,
    lang_override: Option<String>,
    runs: usize,
    warmup: usize,
    timeout_ms: u64,
    use_docker: bool,
    stdin_file: Option<String>,
    export_fmt: Option<String>,
    out_file: Option<String>,
}

fn parse_run_flags(args: &[String]) -> Result<CliRunFlags, String> {
    let mut flags = CliRunFlags {
        files: Vec::new(),
        lang_override: None,
        runs: 5,
        warmup: 1,
        timeout_ms: 30_000,
        use_docker: false,
        stdin_file: None,
        export_fmt: None,
        out_file: None,
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--runs" | "-n" => {
                i += 1;
                let v = args.get(i).ok_or("--runs requires a number")?;
                flags.runs = v.parse().map_err(|_| format!("Invalid --runs '{}'", v))?;
            }
            "--warmup" | "-w" => {
                i += 1;
                let v = args.get(i).ok_or("--warmup requires a number")?;
                flags.warmup = v.parse().map_err(|_| format!("Invalid --warmup '{}'", v))?;
            }
            "--timeout" | "-t" => {
                i += 1;
                let v = args.get(i).ok_or("--timeout requires milliseconds")?;
                flags.timeout_ms = v.parse().map_err(|_| format!("Invalid --timeout '{}'", v))?;
            }
            "--lang" | "-l" => {
                i += 1;
                let v = args.get(i).ok_or("--lang requires a language id")?;
                flags.lang_override = Some(v.clone());
            }
            "--docker" => {
                flags.use_docker = true;
            }
            "--stdin" => {
                i += 1;
                let v = args.get(i).ok_or("--stdin requires a file path")?;
                flags.stdin_file = Some(v.clone());
            }
            "--export" => {
                i += 1;
                let v = args.get(i).ok_or("--export requires json|csv|md")?;
                flags.export_fmt = Some(v.to_lowercase());
            }
            "--out" | "-o" => {
                i += 1;
                let v = args.get(i).ok_or("--out requires a file path")?;
                flags.out_file = Some(v.clone());
            }
            other if other.starts_with('-') => {
                return Err(format!("Unknown flag '{}'", other));
            }
            file => {
                flags.files.push(file.to_string());
            }
        }
        i += 1;
    }

    Ok(flags)
}

pub fn cmd_run(args: &[String]) -> i32 {
    let flags = match parse_run_flags(args) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Error: {}", e);
            return 1;
        }
    };

    if flags.files.is_empty() {
        eprintln!("Error: Please specify at least one source file. Example: polygauge run sieve.c sieve.py");
        return 1;
    }

    execute_files(flags)
}

pub fn cmd_suite(args: &[String]) -> i32 {
    let mut flags = match parse_run_flags(args) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("Error: {}", e);
            return 1;
        }
    };

    if flags.files.is_empty() {
        eprintln!("Error: Please specify a directory. Example: polygauge suite examples/prime_sieve");
        return 1;
    }

    let dir_path = Path::new(&flags.files[0]);
    if !dir_path.is_dir() {
        eprintln!("Error: '{}' is not a directory", dir_path.display());
        return 1;
    }

    let langs = config::load_languages(&config::languages_file_path());
    let mut discovered = Vec::new();
    match fs::read_dir(dir_path) {
        Ok(entries) => {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                        if config::find_by_extension(&langs, ext).is_some() {
                            discovered.push(p.to_string_lossy().to_string());
                        }
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("Error reading directory: {}", e);
            return 1;
        }
    }

    discovered.sort();
    if discovered.is_empty() {
        eprintln!(
            "No recognized source files found in '{}'",
            dir_path.display()
        );
        return 1;
    }

    flags.files = discovered;
    execute_files(flags)
}

fn execute_files(flags: CliRunFlags) -> i32 {
    let langs = config::load_languages(&config::languages_file_path());

    let stdin_data = match &flags.stdin_file {
        Some(p) => match fs::read_to_string(p) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("Error reading stdin file '{}': {}", p, e);
                return 1;
            }
        },
        None => String::new(),
    };

    let mut targets = Vec::new();
    for file in &flags.files {
        let p = Path::new(file);
        let code = match fs::read_to_string(p) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("Error reading '{}': {}", file, e);
                return 1;
            }
        };

        let lang_id = if let Some(ref ov) = flags.lang_override {
            ov.clone()
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            match config::find_by_extension(&langs, ext) {
                Some(cfg) => cfg.id.clone(),
                None => {
                    eprintln!(
                        "Error: Unrecognized extension '.{}' for '{}'. Pass --lang <id> or add it to languages.json.",
                        ext, file
                    );
                    return 1;
                }
            }
        } else {
            eprintln!("Error: File '{}' has no extension. Pass --lang <id>.", file);
            return 1;
        };

        let label = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(file)
            .to_string();

        targets.push(BenchmarkTarget {
            lang_id,
            label,
            code,
            use_docker: flags.use_docker,
            extra_args: Vec::new(),
        });
    }

    let opts = BenchmarkOptions {
        warmup_runs: flags.warmup,
        measured_runs: flags.runs.max(1),
        timeout_ms: flags.timeout_ms,
        stdin_data,
        sample_interval_ms: 5,
    };

    println!(
        "Running {} target(s) | warmup={} | runs={} | mode={}\n",
        targets.len(),
        opts.warmup_runs,
        opts.measured_runs,
        if flags.use_docker { "docker" } else { "local" }
    );

    let suite = runner::run_suite(&targets, &langs, &opts);
    print_suite_table(&suite);

    if let Some(fmt) = flags.export_fmt {
        let content = match fmt.as_str() {
            "json" => suite.to_json().to_json_pretty(),
            "csv" => render_csv(&suite),
            "md" | "markdown" => render_markdown(&suite),
            other => {
                eprintln!("Unknown export format '{}'. Use json, csv, or md.", other);
                return 1;
            }
        };
        if let Some(out_path) = flags.out_file {
            if let Err(e) = fs::write(&out_path, content) {
                eprintln!("Failed to write '{}': {}", out_path, e);
                return 1;
            }
            println!("\nExported {} report to {}", fmt, out_path);
        } else {
            println!("\n--- EXPORT ({}) ---\n{}", fmt.to_uppercase(), content);
        }
    }

    if suite.results.iter().all(|r| r.success) {
        0
    } else {
        1
    }
}

fn fastest_median(results: &[TargetResult]) -> Option<f64> {
    results
        .iter()
        .filter_map(|r| r.stats.as_ref().map(|s| s.median_ms))
        .filter(|&m| m > 0.0)
        .fold(None, |acc, m| match acc {
            None => Some(m),
            Some(best) => Some(best.min(m)),
        })
}

fn print_suite_table(suite: &SuiteResult) {
    let best_ms = fastest_median(&suite.results);

    println!(
        "{:<22} {:<7} {:<10} {:<11} {:<11} {:<11} {:<11} {:<10} RELATIVE",
        "TARGET", "MODE", "COMPILE", "MIN", "MEDIAN", "MEAN", "PEAK RSS", "CPU"
    );
    println!("{}", "-".repeat(108));

    for r in &suite.results {
        if let Some(ref st) = r.stats {
            let compile_str = r
                .compile_time_ms
                .map(runner::format_duration_ms)
                .unwrap_or_else(|| "-".to_string());
            let rel_str = match best_ms {
                Some(best) if best > 0.0 => {
                    let ratio = st.median_ms / best;
                    if (ratio - 1.0).abs() < 0.01 {
                        "1.00x (fastest)".to_string()
                    } else {
                        format!("{:.2}x", ratio)
                    }
                }
                _ => "-".to_string(),
            };
            let total_cpu = st.mean_user_cpu_ms + st.mean_kernel_cpu_ms;
            let label_short: String = r.label.chars().take(21).collect();
            println!(
                "{:<22} {:<7} {:<10} {:<11} {:<11} {:<11} {:<11} {:<10} {}",
                label_short,
                r.mode,
                compile_str,
                runner::format_duration_ms(st.min_ms),
                runner::format_duration_ms(st.median_ms),
                runner::format_duration_ms(st.mean_ms),
                runner::format_bytes(st.peak_rss_bytes),
                runner::format_duration_ms(total_cpu),
                rel_str
            );
        } else {
            let label_short: String = r.label.chars().take(21).collect();
            println!(
                "{:<22} {:<7} ERROR: {}",
                label_short,
                r.mode,
                r.error.as_deref().unwrap_or("Unknown error")
            );
        }
    }
}

pub fn render_csv(suite: &SuiteResult) -> String {
    let mut out = String::from(
        "label,lang_id,mode,success,compile_ms,min_ms,median_ms,mean_ms,p95_ms,max_ms,stddev_ms,peak_rss_bytes,user_cpu_ms,kernel_cpu_ms,error\n",
    );
    for r in &suite.results {
        if let Some(ref st) = r.stats {
            out.push_str(&format!(
                "\"{}\",{},{},true,{},{:.4},{:.4},{:.4},{:.4},{:.4},{:.4},{},{:.4},{:.4},\n",
                r.label.replace('"', "\"\""),
                r.lang_id,
                r.mode,
                r.compile_time_ms
                    .map(|v| format!("{:.4}", v))
                    .unwrap_or_default(),
                st.min_ms,
                st.median_ms,
                st.mean_ms,
                st.p95_ms,
                st.max_ms,
                st.stddev_ms,
                st.peak_rss_bytes,
                st.mean_user_cpu_ms,
                st.mean_kernel_cpu_ms
            ));
        } else {
            out.push_str(&format!(
                "\"{}\",{},{},false,,,,,,,,,,,\"{}\"\n",
                r.label.replace('"', "\"\""),
                r.lang_id,
                r.mode,
                r.error.as_deref().unwrap_or("").replace('"', "\"\"")
            ));
        }
    }
    out
}

pub fn render_markdown(suite: &SuiteResult) -> String {
    let best_ms = fastest_median(&suite.results);
    let mut out = String::from(
        "| Target | Language | Mode | Compile | Min | Median | Mean | Peak RSS | Relative |\n\
         | --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |\n",
    );
    for r in &suite.results {
        if let Some(ref st) = r.stats {
            let compile = r
                .compile_time_ms
                .map(runner::format_duration_ms)
                .unwrap_or_else(|| "-".to_string());
            let rel = match best_ms {
                Some(best) if best > 0.0 => format!("{:.2}x", st.median_ms / best),
                _ => "-".to_string(),
            };
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | **{}** | {} | {} | {} |\n",
                r.label,
                r.lang_name,
                r.mode,
                compile,
                runner::format_duration_ms(st.min_ms),
                runner::format_duration_ms(st.median_ms),
                runner::format_duration_ms(st.mean_ms),
                runner::format_bytes(st.peak_rss_bytes),
                rel
            ));
        } else {
            out.push_str(&format!(
                "| {} | {} | {} | - | - | FAILED | - | - | {} |\n",
                r.label,
                r.lang_name,
                r.mode,
                r.error.as_deref().unwrap_or("Error")
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_run_flags_valid() {
        let args: Vec<String> = vec![
            "a.rs", "b.py", "--runs", "10", "--warmup", "2", "--timeout", "5000", "--docker",
            "--export", "md", "--out", "report.md",
        ]
        .into_iter()
        .map(String::from)
        .collect();

        let flags = parse_run_flags(&args).expect("flags should parse");
        assert_eq!(flags.files, vec!["a.rs", "b.py"]);
        assert_eq!(flags.runs, 10);
        assert_eq!(flags.warmup, 2);
        assert_eq!(flags.timeout_ms, 5000);
        assert!(flags.use_docker);
        assert_eq!(flags.export_fmt.as_deref(), Some("md"));
        assert_eq!(flags.out_file.as_deref(), Some("report.md"));
    }

    #[test]
    fn parse_run_flags_rejects_unknown() {
        let args = vec!["--nope".to_string()];
        assert!(parse_run_flags(&args).is_err());
    }
}
