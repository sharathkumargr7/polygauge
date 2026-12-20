# PolyGauge

**Zero-dependency polyglot performance & OS memory benchmarking studio (Web UI + CLI) written in pure Rust.**

[![CI](https://github.com/sharathkumargr7/polygauge/actions/workflows/ci.yml/badge.svg)](https://github.com/sharathkumargr7/polygauge/actions/workflows/ci.yml)
[![Zero Dependencies](https://img.shields.io/badge/dependencies-0-brightgreen.svg)](#why-rust-with-zero-dependencies)
[![Languages](https://img.shields.io/badge/languages-22%2B%20%28extensible%29-38bdf8.svg)](#supported-languages)
[![License: Apache-2.0](https://img.shields.io/badge/License-Apache_2.0-blue.svg)](LICENSE)
[![Rust 2024](https://img.shields.io/badge/rust-2024-orange.svg)](Cargo.toml)

Run **any programming language** side-by-side—locally on bare metal or inside isolated Docker containers—and inspect exact execution times, peak memory footprint, CPU cycles, page faults, startup overhead vs. net compute, and live RSS-over-time curves in a single self-contained native binary.

![PolyGauge Web Dashboard](docs/dashboard.png)

---

## Highlights

- **Any Programming Language:** Ships with **22 preconfigured languages** (`C`, `C++`, `Rust`, `Go`, `Zig`, `Python`, `JavaScript`, `TypeScript`, `Java`, `C#`, `Ruby`, `PHP`, `Lua`, `Perl`, `Dart`, `Swift`, `Kotlin`, `Haskell`, `Julia`, `R`, `Bash`, `PowerShell`) and lets you add *any* compiler, interpreter, or custom language via the **Languages** tab or `languages.json`.
- **Direct OS Kernel Profiling (No Wrapper Overhead):**
  - **Windows:** Native Win32 **Job Objects** (entire process-tree memory accounting + `--max-memory` enforcement), `QueryProcessCycleTime` (exact hardware CPU cycles), `K32GetProcessMemoryInfo` (`PeakWorkingSetSize`, `PeakPagefileUsage`, `PageFaultCount`), `GetProcessTimes`, and `WaitForSingleObject`.
  - **Linux & macOS:** Native `wait4` (`rusage`: `ru_maxrss`, `ru_utime`, `ru_stime`, page faults), Linux `RLIMIT_AS` memory caps, plus live `/proc/<pid>/status` memory timeline sampling.
- **Output Verification & Startup Calibration:**
  - Automatically verifies identical `stdout` across all languages (consensus check + mismatch alerts) so a buggy "fast" implementation can't silently win.
  - Optional `--calibrate` mode measures each runtime's empty-program baseline to separate **runtime boot overhead** from **net algorithm compute time**.
- **Hybrid Local + Docker Execution:**
  - Benchmarks installed compilers/interpreters directly on bare metal for lowest-jitter timing.
  - Toggle **Docker** per card (or `--docker` in CLI) to run languages you don't have installed locally inside `--network none` containers—executing warmup + measured runs inside a single container to exclude container cold-start overhead.
- **Interactive Offline Web Arena + Shareable Suites:**
  - Side-by-side code editor cards, 4 built-in benchmark presets (*Prime Sieve 1M*, *Recursive Fibonacci*, *Memory Sort 500K*, *40 MB Allocation Stress*), interactive SVG hover tooltips & crosshairs on live RSS-over-time curves, per-run distribution dots with **Tukey IQR outlier flagging**, portable `.polygauge.json` suite import/export (runnable in both Web UI and CLI), and 1-click **Markdown / CSV / JSON** export.
- **Zero External Dependencies:** Compiles offline using only Rust `std` with the entire Web UI embedded into the binary.

---

## Sample Benchmark Output (`Prime Sieve 1,000,000`)

Measured on Windows 11 (`x86_64`, 16 threads, 1 warmup + 5 measured runs):

| Target | Mode | Compile | Min | Median | Mean | Peak RSS | Page Faults | Relative |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| **Rust** | local | 508.13 ms | 10.77 ms | **12.56 ms** | 12.30 ms | **4.70 MB** | 1,355 | **1.00x (fastest)** |
| **Python 3** | local | - | 45.56 ms | **47.42 ms** | 48.40 ms | **11.96 MB** | 3,344 | 3.77x |
| **JavaScript (Node.js)** | local | - | 74.27 ms | **81.32 ms** | 80.58 ms | **39.07 MB** | 10,956 | 6.47x |

---

## Quick Start

### Option A: Build from Source (Rust 1.85+, offline-capable)
```bash
git clone https://github.com/sharathkumargr7/polygauge.git
cd polygauge
cargo run --release
```
Open **http://127.0.0.1:8787** in your browser.

*(On Windows, you can also just double-click `run.bat` to build, detect toolchains, and launch the dashboard automatically.)*

### Option B: CLI Usage
```bash
# Build the standalone binary
cargo build --release

# Scan installed compilers, interpreters, and Docker availability
./target/release/polygauge langs

# Benchmark individual source files side-by-side
./target/release/polygauge run examples/prime_sieve/sieve.rs examples/prime_sieve/sieve.py examples/prime_sieve/sieve.js --runs 10 --warmup 2

# Benchmark with startup calibration & hard 256 MB memory limit
./target/release/polygauge run examples/prime_sieve/sieve.rs examples/prime_sieve/sieve.py --runs 10 --calibrate --max-memory 256

# Run a shareable .polygauge.json suite exported from the Web UI
./target/release/polygauge suite suite.polygauge.json --export md

# Benchmark every recognized source file in a folder and export Markdown
./target/release/polygauge suite examples/prime_sieve --runs 5 --export md --out report.md

# Benchmark inside Docker containers instead of local toolchains
./target/release/polygauge run examples/prime_sieve/sieve.go examples/prime_sieve/sieve.c --docker

# Start Web Studio on a custom port
./target/release/polygauge serve --port 9000
```

---

## How PolyGauge Compares

| Feature | PolyGauge | Hyperfine | Poop |
| --- | :---: | :---: | :---: |
| Wall-clock stats (Min / Median / Mean / P95 / StdDev) | Yes | Yes | Yes |
| Native Peak RSS & Page Faults (Windows + Linux + macOS) | Yes | - | Linux only |
| Live Memory-Over-Time Curve | Yes | - | - |
| Built-in Multi-Language Compiler/Runner Registry (22+) | Yes | - | - |
| Hybrid Local + Docker Execution | Yes | - | - |
| Embedded Offline Web Arena & SVG Charts | Yes | - | - |
| Zero External Dependencies | Yes | - | Yes |

---

## Adding Any Programming Language

Add any language in the **Languages** tab of the Web UI or in `languages.json`:

```json
{
  "id": "nim",
  "name": "Nim",
  "extension": "nim",
  "compile_cmd": "nim c -d:release -o:{output} {source}",
  "run_cmd": "{output}",
  "version_cmd": "nim --version",
  "docker_image": "nimlang/nim:latest",
  "color": "#facc15",
  "sample_code": "echo \"Hello from Nim!\"\n"
}
```

Supported placeholders: `{source}`, `{output}`, `{dir}`, `{classname}`.

---

## Why Rust with Zero Dependencies?

A benchmarking harness should stay out of the way of the code it measures:
- **~2–4 MB binary footprint** with instant startup and zero GC jitter.
- **No supply-chain bloat:** zero crates from crates.io, zero Node/npm build steps, zero browser CDNs.
- **Full transparency:** every line of the JSON parser, HTTP/1.1 server, Win32/POSIX profiler, and SVG renderer lives cleanly inside `src/` and `web/`.

---

## Architecture

```text
polygauge/
├── src/
│   ├── main.rs        # CLI subcommand router
│   ├── profiler.rs    # Native Win32 & Unix wait4 / /proc process profiler
│   ├── runner.rs      # Compile, warmup, multi-run stats & Docker execution engine
│   ├── config.rs      # Language registry & parallel toolchain auto-detection
│   ├── server.rs      # Zero-dependency multi-threaded HTTP/1.1 & REST API server
│   ├── cli.rs         # Terminal tables & JSON/CSV/Markdown report exporters
│   ├── presets.rs     # Built-in benchmark suites & local history persistence
│   └── json.rs        # Self-contained RFC 8259 JSON parser & serializer
├── web/
│   ├── index.html     # Embedded Web Studio UI
│   ├── styles.css     # Dark developer dashboard styling
│   └── app.js         # Arena state, API client & custom SVG charts
├── examples/          # Ready-to-run multi-language benchmark suites
└── languages.json     # Editable registry of 22+ programming languages
```

---

## Development & Tests

```bash
cargo test
cargo build --release
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for guidelines on adding new languages or features.

## License

Licensed under the [Apache License, Version 2.0](LICENSE).
