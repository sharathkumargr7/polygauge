use crate::config::{self, LanguageConfig};
use crate::json::{self, JsonValue};
use crate::presets;
use crate::runner::{self, BenchmarkOptions, BenchmarkTarget};
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

const EMBEDDED_INDEX_HTML: &str = include_str!("../web/index.html");
const EMBEDDED_STYLES_CSS: &str = include_str!("../web/styles.css");
const EMBEDDED_APP_JS: &str = include_str!("../web/app.js");

const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

struct AppState {
    langs: Mutex<Vec<LanguageConfig>>,
    langs_path: PathBuf,
}

struct HttpRequest {
    method: String,
    path: String,
    body: String,
}

pub fn serve(host: &str, port: u16) -> Result<(), String> {
    let addr = format!("{}:{}", host, port);
    let listener = TcpListener::bind(&addr)
        .map_err(|e| format!("Failed to bind to {}: {}", addr, e))?;

    let langs_path = config::languages_file_path();
    let langs = config::load_languages(&langs_path);
    let state = Arc::new(AppState {
        langs: Mutex::new(langs),
        langs_path,
    });

    println!("============================================================");
    println!("  PolyGauge Studio running at http://{}", addr);
    println!("  Press Ctrl+C to stop");
    println!("============================================================");

    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let st = Arc::clone(&state);
                thread::spawn(move || {
                    handle_connection(stream, st);
                });
            }
            Err(e) => {
                eprintln!("Accept error: {}", e);
            }
        }
    }
    Ok(())
}

fn read_http_request(stream: &mut TcpStream) -> Option<HttpRequest> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut request_line = String::new();
    if reader.read_line(&mut request_line).ok()? == 0 {
        return None;
    }

    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return None;
    }
    let method = parts[0].to_uppercase();
    let raw_target = parts[1];
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_string();

    let mut headers = HashMap::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).ok()? == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }

    let content_len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .min(MAX_BODY_BYTES);

    let mut body_bytes = vec![0u8; content_len];
    if content_len > 0 {
        reader.read_exact(&mut body_bytes).ok()?;
    }
    let body = String::from_utf8_lossy(&body_bytes).to_string();

    Some(HttpRequest { method, path, body })
}

fn send_response(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let header = format!(
        "HTTP/1.1 {}\r\n\
         Content-Type: {}\r\n\
         Content-Length: {}\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type\r\n\
         Cache-Control: no-cache\r\n\
         Connection: close\r\n\r\n",
        status,
        content_type,
        body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
}

fn send_json(stream: &mut TcpStream, status: &str, val: &JsonValue) {
    let text = val.to_json_string();
    send_response(
        stream,
        status,
        "application/json; charset=utf-8",
        text.as_bytes(),
    );
}

fn send_error(stream: &mut TcpStream, status: &str, msg: &str) {
    let mut map = JsonValue::obj();
    map.insert("error".to_string(), JsonValue::from_str(msg));
    send_json(stream, status, &JsonValue::Object(map));
}

fn load_web_asset(filename: &str, fallback: &'static str) -> String {
    let disk_path = PathBuf::from("web").join(filename);
    fs::read_to_string(disk_path).unwrap_or_else(|_| fallback.to_string())
}

fn handle_connection(mut stream: TcpStream, state: Arc<AppState>) {
    let req = match read_http_request(&mut stream) {
        Some(r) => r,
        None => return,
    };

    if req.method == "OPTIONS" {
        send_response(&mut stream, "204 No Content", "text/plain", b"");
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => {
            let html = load_web_asset("index.html", EMBEDDED_INDEX_HTML);
            send_response(
                &mut stream,
                "200 OK",
                "text/html; charset=utf-8",
                html.as_bytes(),
            );
        }
        ("GET", "/styles.css") => {
            let css = load_web_asset("styles.css", EMBEDDED_STYLES_CSS);
            send_response(
                &mut stream,
                "200 OK",
                "text/css; charset=utf-8",
                css.as_bytes(),
            );
        }
        ("GET", "/app.js") => {
            let js = load_web_asset("app.js", EMBEDDED_APP_JS);
            send_response(
                &mut stream,
                "200 OK",
                "application/javascript; charset=utf-8",
                js.as_bytes(),
            );
        }
        ("GET", "/api/system") => {
            let docker_ver = config::detect_docker();
            let cores = thread::available_parallelism()
                .map(|p| p.get())
                .unwrap_or(1);
            let mut map = JsonValue::obj();
            map.insert("os".to_string(), JsonValue::from_str(std::env::consts::OS));
            map.insert(
                "arch".to_string(),
                JsonValue::from_str(std::env::consts::ARCH),
            );
            map.insert("cpu_cores".to_string(), JsonValue::from_u64(cores as u64));
            map.insert(
                "docker_version".to_string(),
                match docker_ver {
                    Some(v) => JsonValue::from_str(&v),
                    None => JsonValue::Null,
                },
            );
            map.insert(
                "version".to_string(),
                JsonValue::from_str(env!("CARGO_PKG_VERSION")),
            );
            send_json(&mut stream, "200 OK", &JsonValue::Object(map));
        }
        ("GET", "/api/languages") => {
            let langs_snapshot = {
                let guard = state.langs.lock().unwrap();
                guard.clone()
            };
            let (statuses, docker_ver) = config::detect_all_languages(&langs_snapshot);
            let mut map = JsonValue::obj();
            map.insert(
                "docker_version".to_string(),
                match docker_ver {
                    Some(v) => JsonValue::from_str(&v),
                    None => JsonValue::Null,
                },
            );
            map.insert(
                "languages".to_string(),
                JsonValue::Array(statuses.iter().map(|s| s.to_json()).collect()),
            );
            send_json(&mut stream, "200 OK", &JsonValue::Object(map));
        }
        ("POST", "/api/languages") => {
            let parsed = match json::parse(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    send_error(&mut stream, "400 Bad Request", &format!("Invalid JSON: {}", e));
                    return;
                }
            };
            let new_cfg = match LanguageConfig::from_json(&parsed) {
                Ok(c) => c,
                Err(e) => {
                    send_error(&mut stream, "400 Bad Request", &e);
                    return;
                }
            };

            {
                let mut guard = state.langs.lock().unwrap();
                if let Some(existing) = guard.iter_mut().find(|l| l.id == new_cfg.id) {
                    *existing = new_cfg.clone();
                } else {
                    guard.push(new_cfg.clone());
                }
                if let Err(e) = config::save_languages(&state.langs_path, &guard) {
                    send_error(&mut stream, "500 Internal Server Error", &e);
                    return;
                }
            }

            let docker_avail = config::detect_docker().is_some();
            let status = config::detect_language(&new_cfg, docker_avail);
            send_json(&mut stream, "200 OK", &status.to_json());
        }
        ("DELETE", p) if p.starts_with("/api/languages/") => {
            let id = p.trim_start_matches("/api/languages/").trim().to_lowercase();
            let removed = {
                let mut guard = state.langs.lock().unwrap();
                let before = guard.len();
                guard.retain(|l| l.id != id);
                let did_remove = guard.len() < before;
                if did_remove {
                    let _ = config::save_languages(&state.langs_path, &guard);
                }
                did_remove
            };
            if removed {
                let mut map = JsonValue::obj();
                map.insert("deleted".to_string(), JsonValue::from_str(&id));
                send_json(&mut stream, "200 OK", &JsonValue::Object(map));
            } else {
                send_error(
                    &mut stream,
                    "404 Not Found",
                    &format!("Language '{}' not found", id),
                );
            }
        }
        ("GET", "/api/presets") => {
            send_json(&mut stream, "200 OK", &presets::builtin_presets_json());
        }
        ("GET", "/api/history") => {
            let hist = presets::load_history();
            send_json(&mut stream, "200 OK", &JsonValue::Array(hist));
        }
        ("DELETE", "/api/history") => {
            if let Err(e) = presets::clear_history() {
                send_error(&mut stream, "500 Internal Server Error", &e);
            } else {
                let mut map = JsonValue::obj();
                map.insert("cleared".to_string(), JsonValue::Bool(true));
                send_json(&mut stream, "200 OK", &JsonValue::Object(map));
            }
        }
        ("POST", "/api/benchmark") => {
            handle_benchmark(&mut stream, &req.body, &state);
        }
        _ => {
            send_error(&mut stream, "404 Not Found", "Endpoint not found");
        }
    }
}

fn handle_benchmark(stream: &mut TcpStream, body: &str, state: &Arc<AppState>) {
    let parsed = match json::parse(body) {
        Ok(v) => v,
        Err(e) => {
            send_error(stream, "400 Bad Request", &format!("Invalid JSON: {}", e));
            return;
        }
    };

    let targets_val = match parsed.get("targets").and_then(|v| v.as_array()) {
        Some(a) if !a.is_empty() => a,
        _ => {
            send_error(
                stream,
                "400 Bad Request",
                "'targets' must be a non-empty array",
            );
            return;
        }
    };

    let mut targets = Vec::with_capacity(targets_val.len());
    for item in targets_val {
        let lang_id = match item.get("lang_id").and_then(|v| v.as_str()) {
            Some(s) => s.to_string(),
            None => {
                send_error(stream, "400 Bad Request", "Each target requires 'lang_id'");
                return;
            }
        };
        let label = item
            .get("label")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let code = item
            .get("code")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let use_docker = item
            .get("use_docker")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let extra_args = item
            .get("extra_args")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|x| x.as_str().map(|s| s.to_string()))
                    .collect()
            })
            .unwrap_or_default();

        targets.push(BenchmarkTarget {
            lang_id,
            label,
            code,
            use_docker,
            extra_args,
        });
    }

    let opts = BenchmarkOptions {
        warmup_runs: parsed
            .get("warmup_runs")
            .and_then(|v| v.as_usize())
            .unwrap_or(1)
            .min(50),
        measured_runs: parsed
            .get("measured_runs")
            .and_then(|v| v.as_usize())
            .unwrap_or(5)
            .clamp(1, 100),
        timeout_ms: parsed
            .get("timeout_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(30_000)
            .clamp(500, 300_000),
        stdin_data: parsed
            .get("stdin_data")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        sample_interval_ms: parsed
            .get("sample_interval_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(5)
            .clamp(2, 100),
        max_memory_bytes: parsed
            .get("max_memory_mb")
            .and_then(|v| v.as_u64())
            .filter(|&mb| mb > 0)
            .map(|mb| mb.clamp(16, 65_536).saturating_mul(1024 * 1024)),
        verify_output: parsed
            .get("verify_output")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        calibrate_startup: parsed
            .get("calibrate_startup")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };

    let langs_snapshot = {
        let guard = state.langs.lock().unwrap();
        guard.clone()
    };

    let suite = runner::run_suite(&targets, &langs_snapshot, &opts);
    presets::save_to_history(&suite);
    send_json(stream, "200 OK", &suite.to_json());
}
