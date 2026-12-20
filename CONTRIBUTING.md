# Contributing to PolyGauge

Contributions are welcome — especially new language definitions, benchmark presets, and OS profiling enhancements!

## Adding a New Programming Language

Most languages require **zero Rust code changes** — just add an entry to `languages.json`:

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

### Supported Placeholders
- `{source}` — generated source file path
- `{output}` — compiled binary path (automatically gets `.exe` on Windows)
- `{dir}` — isolated temporary working directory
- `{classname}` — auto-detected Java class name (`main` otherwise)

### Checklist for Language PRs
1. Ensure `id` is lowercase and unique.
2. Provide a clean, fast `sample_code` (ideally the 1,000,000 Prime Sieve matching the built-in languages).
3. Include an official or well-maintained `docker_image` so users without the local toolchain can still benchmark it.
4. Run `cargo test` to verify `languages.json` parses cleanly and passes all integrity checks.

## Local Development

PolyGauge has **zero external Rust crate dependencies**, so building is fast and works offline:

```bash
cargo test
cargo run --release
```

When running from the repo root, edits to `web/index.html`, `web/styles.css`, and `web/app.js` are served directly from disk — just refresh your browser without recompiling!

## Pull Request Guidelines
- Keep the crate **dependency-free** (`std` + native OS FFI only).
- Add unit tests for any new parser, stats, or runner logic.
- Ensure `cargo test` and `cargo build --release` succeed cleanly.
