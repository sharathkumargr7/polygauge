use crate::json::{self, JsonValue};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const EMBEDDED_LANGUAGES_JSON: &str = include_str!("../languages.json");

#[derive(Debug, Clone)]
pub struct LanguageConfig {
    pub id: String,
    pub name: String,
    pub extension: String,
    pub compile_cmd: String,
    pub run_cmd: String,
    pub version_cmd: String,
    pub docker_image: String,
    pub color: String,
    pub sample_code: String,
}

#[derive(Debug, Clone)]
pub struct LanguageStatus {
    pub config: LanguageConfig,
    pub installed: bool,
    pub version: String,
    pub docker_available: bool,
}

impl LanguageConfig {
    pub fn from_json(v: &JsonValue) -> Result<Self, String> {
        let id = v
            .get("id")
            .and_then(|x| x.as_str())
            .ok_or_else(|| "Language entry missing 'id'".to_string())?
            .trim()
            .to_lowercase();
        if id.is_empty() {
            return Err("Language 'id' cannot be empty".to_string());
        }
        let name = v
            .get("name")
            .and_then(|x| x.as_str())
            .unwrap_or(&id)
            .to_string();
        let extension = v
            .get("extension")
            .and_then(|x| x.as_str())
            .unwrap_or(&id)
            .trim_start_matches('.')
            .to_string();
        let compile_cmd = v
            .get("compile_cmd")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let run_cmd = v
            .get("run_cmd")
            .and_then(|x| x.as_str())
            .ok_or_else(|| format!("Language '{}' missing 'run_cmd'", id))?
            .to_string();
        let version_cmd = v
            .get("version_cmd")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let docker_image = v
            .get("docker_image")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let color = v
            .get("color")
            .and_then(|x| x.as_str())
            .unwrap_or("#38bdf8")
            .to_string();
        let sample_code = v
            .get("sample_code")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();

        Ok(Self {
            id,
            name,
            extension,
            compile_cmd,
            run_cmd,
            version_cmd,
            docker_image,
            color,
            sample_code,
        })
    }

    pub fn to_json(&self) -> JsonValue {
        let mut map = JsonValue::obj();
        map.insert("id".to_string(), JsonValue::from_str(&self.id));
        map.insert("name".to_string(), JsonValue::from_str(&self.name));
        map.insert(
            "extension".to_string(),
            JsonValue::from_str(&self.extension),
        );
        map.insert(
            "compile_cmd".to_string(),
            JsonValue::from_str(&self.compile_cmd),
        );
        map.insert("run_cmd".to_string(), JsonValue::from_str(&self.run_cmd));
        map.insert(
            "version_cmd".to_string(),
            JsonValue::from_str(&self.version_cmd),
        );
        map.insert(
            "docker_image".to_string(),
            JsonValue::from_str(&self.docker_image),
        );
        map.insert("color".to_string(), JsonValue::from_str(&self.color));
        map.insert(
            "sample_code".to_string(),
            JsonValue::from_str(&self.sample_code),
        );
        JsonValue::Object(map)
    }
}

impl LanguageStatus {
    pub fn to_json(&self) -> JsonValue {
        let mut map = match self.config.to_json() {
            JsonValue::Object(m) => m,
            _ => JsonValue::obj(),
        };
        map.insert("installed".to_string(), JsonValue::Bool(self.installed));
        map.insert("version".to_string(), JsonValue::from_str(&self.version));
        map.insert(
            "docker_available".to_string(),
            JsonValue::Bool(self.docker_available && !self.config.docker_image.is_empty()),
        );
        JsonValue::Object(map)
    }
}

pub fn languages_file_path() -> PathBuf {
    let cwd_file = PathBuf::from("languages.json");
    if cwd_file.exists() {
        return cwd_file;
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("languages.json");
            if candidate.exists() {
                return candidate;
            }
        }
    }
    cwd_file
}

pub fn load_languages(path: &Path) -> Vec<LanguageConfig> {
    let raw = fs::read_to_string(path).unwrap_or_else(|_| EMBEDDED_LANGUAGES_JSON.to_string());
    parse_languages_json(&raw).unwrap_or_else(|_| {
        parse_languages_json(EMBEDDED_LANGUAGES_JSON).unwrap_or_default()
    })
}

pub fn parse_languages_json(raw: &str) -> Result<Vec<LanguageConfig>, String> {
    let val = json::parse(raw)?;
    let arr = val
        .as_array()
        .ok_or_else(|| "languages.json must be a JSON array".to_string())?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Ok(cfg) = LanguageConfig::from_json(item) {
            out.push(cfg);
        }
    }
    Ok(out)
}

pub fn save_languages(path: &Path, langs: &[LanguageConfig]) -> Result<(), String> {
    let arr = JsonValue::Array(langs.iter().map(|l| l.to_json()).collect());
    fs::write(path, arr.to_json_pretty())
        .map_err(|e| format!("Failed to write {}: {}", path.display(), e))
}

pub fn find_by_id<'a>(langs: &'a [LanguageConfig], id: &str) -> Option<&'a LanguageConfig> {
    let lower = id.trim().to_lowercase();
    langs.iter().find(|l| l.id == lower)
}

pub fn find_by_extension<'a>(
    langs: &'a [LanguageConfig],
    ext: &str,
) -> Option<&'a LanguageConfig> {
    let lower = ext.trim().trim_start_matches('.').to_lowercase();
    langs.iter().find(|l| l.extension.to_lowercase() == lower)
}

pub fn split_command_args(cmd: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for c in cmd.chars() {
        match c {
            '\'' if !in_double => {
                in_single = !in_single;
            }
            '"' if !in_single => {
                in_double = !in_double;
            }
            c if c.is_whitespace() && !in_single && !in_double => {
                if !cur.is_empty() {
                    args.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

pub fn run_version_probe(cmd: &str) -> Option<String> {
    let parts = split_command_args(cmd);
    if parts.is_empty() {
        return None;
    }
    let output = Command::new(&parts[0])
        .args(&parts[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .ok()?;

    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = if stdout.trim().is_empty() {
        stderr
    } else {
        stdout
    };
    let line = combined
        .lines()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string())
        .unwrap_or_else(|| "installed".to_string());
    Some(line)
}

pub fn detect_docker() -> Option<String> {
    run_version_probe("docker --version")
}

pub fn detect_language(cfg: &LanguageConfig, docker_available: bool) -> LanguageStatus {
    let mut version = if cfg.version_cmd.trim().is_empty() {
        None
    } else {
        run_version_probe(&cfg.version_cmd)
    };

    // Fallback: python -> python3 / py -3 on systems where python isn't aliased
    if version.is_none() && cfg.id == "python" {
        version = run_version_probe("python3 --version")
            .or_else(|| run_version_probe("py -3 --version"));
    }

    LanguageStatus {
        config: cfg.clone(),
        installed: version.is_some(),
        version: version.unwrap_or_default(),
        docker_available,
    }
}

pub fn detect_all_languages(langs: &[LanguageConfig]) -> (Vec<LanguageStatus>, Option<String>) {
    let docker_ver = detect_docker();
    let docker_avail = docker_ver.is_some();

    let statuses: Vec<LanguageStatus> = std::thread::scope(|s| {
        let handles: Vec<_> = langs
            .iter()
            .map(|cfg| s.spawn(move || detect_language(cfg, docker_avail)))
            .collect();
        handles
            .into_iter()
            .filter_map(|h| h.join().ok())
            .collect()
    });

    (statuses, docker_ver)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn embedded_languages_parse_with_unique_ids() {
        let langs = parse_languages_json(EMBEDDED_LANGUAGES_JSON)
            .expect("embedded languages.json must parse");
        assert!(langs.len() >= 20, "expected at least 20 built-in languages");

        let mut ids = HashSet::new();
        for lang in &langs {
            assert!(ids.insert(lang.id.clone()), "duplicate language id: {}", lang.id);
            assert!(!lang.run_cmd.trim().is_empty(), "empty run_cmd for {}", lang.id);
            assert!(!lang.extension.is_empty(), "empty extension for {}", lang.id);
        }

        assert!(find_by_id(&langs, "rust").is_some());
        assert!(find_by_extension(&langs, "py").map(|l| l.id.as_str()) == Some("python"));
        assert!(find_by_extension(&langs, ".rs").map(|l| l.id.as_str()) == Some("rust"));
    }

    #[test]
    fn split_command_args_preserves_quoted_paths() {
        let args = split_command_args(r#"gcc -O3 -o "C:\My Path\program.exe" 'main file.c' -lm"#);
        assert_eq!(
            args,
            vec![
                "gcc",
                "-O3",
                "-o",
                r"C:\My Path\program.exe",
                "main file.c",
                "-lm"
            ]
        );
    }
}
