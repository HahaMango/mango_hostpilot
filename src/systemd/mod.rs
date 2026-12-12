use crate::errors::AppError;
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use tokio::process::Command;

#[derive(Clone)]
pub struct Systemd {
    major: u32,
}

impl Systemd {
    pub async fn detect() -> Self {
        let major = match Command::new("systemctl").arg("--version").output().await {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                text.lines()
                    .next()
                    .unwrap_or_default()
                    .split_whitespace()
                    .nth(1)
                    .and_then(|value| value.parse::<u32>().ok())
                    .unwrap_or(0)
            }
            _ => 0,
        };
        Self { major }
    }

    pub fn major(&self) -> u32 {
        self.major
    }

    pub fn available(&self) -> bool {
        self.major > 0
    }

    fn supports_json(&self) -> bool {
        self.major >= 253
    }

    pub fn validate_unit(name: &str) -> Result<(), AppError> {
        if name.is_empty() || name.len() > 256 {
            return Err(AppError::bad_request("单元名长度非法"));
        }
        let valid = name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'_' | b'.' | b'@' | b'-'));
        if !valid {
            return Err(AppError::bad_request(
                "单元名包含非法字符，仅允许字母、数字与 :_.@-",
            ));
        }
        Ok(())
    }

    const UNIT_TYPES: [&'static str; 11] = [
        "service",
        "socket",
        "timer",
        "mount",
        "automount",
        "swap",
        "path",
        "slice",
        "scope",
        "target",
        "device",
    ];

    pub fn validate_unit_type(unit_type: Option<&str>) -> Result<&str, AppError> {
        match unit_type {
            Some(value) if Self::UNIT_TYPES.contains(&value) => Ok(value),
            _ => Err(AppError::bad_request("单元类型非法，请选择支持的类型")),
        }
    }

    pub fn validate_unit_state(state: Option<&str>) -> Result<&str, AppError> {
        match state {
            Some(value) if matches!(value, "active" | "inactive" | "failed") => Ok(value),
            _ => Err(AppError::bad_request(
                "单元状态非法，请选择 active、inactive 或 failed",
            )),
        }
    }

    async fn run(&self, args: &[&str]) -> Result<String, AppError> {
        let output = Command::new("systemctl")
            .args(args)
            .output()
            .await
            .map_err(|e| AppError::bad_gateway(format!("无法执行 systemctl: {e}")))?;
        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).into_owned())
        } else {
            let code = output.status.code().unwrap_or(-1);
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            Err(AppError::bad_gateway(format!(
                "systemctl {} 失败（退出码 {code}）",
                args.join(" ")
            ))
            .with_detail(stderr))
        }
    }

    async fn unit_file_states(&self, unit_type: &str) -> HashMap<String, String> {
        let mut map = HashMap::new();
        let mut args: Vec<String> = vec![
            "list-unit-files".into(),
            "--no-pager".into(),
            format!("--type={unit_type}"),
        ];
        if self.supports_json() {
            args.push("--output=json".into());
        } else {
            args.push("--no-legend".into());
            args.push("--plain".into());
        }
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let Ok(text) = self.run(&refs).await else {
            return map;
        };
        if self.supports_json() {
            if let Ok(items) = serde_json::from_str::<Vec<UnitFileRow>>(&text) {
                map = items
                    .into_iter()
                    .filter_map(|item| Some((item.unit_file?, item.state?)))
                    .collect();
            }
            return map;
        }
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(unit), Some(state)) = (parts.next(), parts.next()) {
                map.insert(unit.to_string(), state.to_string());
            }
        }
        map
    }

    pub async fn units(
        &self,
        unit_type: &str,
        state: &str,
        q: Option<&str>,
    ) -> Result<Vec<Value>, AppError> {
        let mut owned: Vec<String> = vec![
            "list-units".into(),
            "--all".into(),
            "--no-pager".into(),
            format!("--type={unit_type}"),
            format!("--state={state}"),
        ];
        if self.supports_json() {
            owned.push("--output=json".into());
        } else {
            owned.push("--plain".into());
            owned.push("--no-legend".into());
        }
        let args: Vec<&str> = owned.iter().map(String::as_str).collect();
        let text = self.run(&args).await?;
        let states = self.unit_file_states(unit_type).await;

        let rows: Vec<UnitRow> = if self.supports_json() {
            serde_json::from_str(&text).unwrap_or_default()
        } else {
            text.lines().filter_map(parse_plain_unit).collect()
        };

        let keyword = q.unwrap_or_default().to_lowercase();
        let mut units: Vec<Value> = Vec::new();
        let mut loaded: HashSet<String> = HashSet::new();

        for UnitRow {
            unit: name,
            load,
            active,
            sub,
            description,
        } in rows
        {
            loaded.insert(name.clone());
            if !keyword.is_empty()
                && !name.to_lowercase().contains(&keyword)
                && !description.to_lowercase().contains(&keyword)
            {
                continue;
            }
            units.push(json!({
                "name": name,
                "load": load,
                "active": active,
                "sub": sub,
                "description": description,
                "unit_file_state": states.get(&name).cloned().unwrap_or_default(),
            }));
        }

        for (name, file_state) in &states {
            if loaded.contains(name) || name.contains("@.") {
                continue;
            }
            if !keyword.is_empty() && !name.to_lowercase().contains(&keyword) {
                continue;
            }
            let load = if file_state == "masked" {
                "masked"
            } else {
                "not-loaded"
            };
            if !matches!(state, "inactive" | "dead") && state != load {
                continue;
            }
            units.push(json!({
                "name": name,
                "load": load,
                "active": "inactive",
                "sub": "dead",
                "description": "",
                "unit_file_state": file_state,
            }));
        }

        units.sort_by(|a, b| {
            a.get("name")
                .and_then(Value::as_str)
                .cmp(&b.get("name").and_then(Value::as_str))
        });
        Ok(units)
    }

    pub async fn show(&self, name: &str) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let text = self
            .run(&["show", name, "--no-pager", "--no-legend"])
            .await?;
        let mut props: HashMap<&str, &str> = HashMap::new();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                props.insert(key, value);
            }
        }
        if props.get("LoadState").copied().unwrap_or_default() == "not-found" {
            return Err(AppError::not_found(format!("未找到单元 {name}")));
        }
        let get = |key: &str| props.get(key).copied().unwrap_or_default().to_string();
        Ok(json!({
            "name": name,
            "description": get("Description"),
            "load_state": get("LoadState"),
            "active_state": get("ActiveState"),
            "sub_state": get("SubState"),
            "unit_file_state": get("UnitFileState"),
            "main_pid": get("MainPID"),
            "exec_main_start_timestamp": get("ExecMainStartTimestamp"),
            "active_enter_timestamp": get("ActiveEnterTimestamp"),
            "memory_current": get("MemoryCurrent"),
            "tasks_current": get("TasksCurrent"),
            "fragment_path": get("FragmentPath"),
        }))
    }

    pub async fn action(&self, name: &str, verb: &str) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let allowed = ["start", "stop", "restart", "reload"];
        if !allowed.contains(&verb) {
            return Err(AppError::bad_request(format!("不支持的操作 {verb}")));
        }
        self.run(&[verb, name, "--no-pager"]).await?;
        self.show(name).await
    }

    pub async fn set_enabled(
        &self,
        name: &str,
        enabled: bool,
        now: bool,
    ) -> Result<Value, AppError> {
        Self::validate_unit(name)?;
        let verb = if enabled { "enable" } else { "disable" };
        let mut args = vec![verb, name, "--no-pager"];
        if now {
            args.push("--now");
        }
        self.run(&args).await?;
        self.show(name).await
    }

    pub async fn summary(&self) -> Result<Value, AppError> {
        let text = self
            .run(&[
                "list-units",
                "--state=failed",
                "--no-legend",
                "--plain",
                "--no-pager",
            ])
            .await?;
        let failed = text.lines().filter(|line| !line.trim().is_empty()).count();
        Ok(json!({ "failed": failed }))
    }
}

#[derive(Deserialize, Default)]
struct UnitRow {
    #[serde(default)]
    unit: String,
    #[serde(default)]
    load: String,
    #[serde(default)]
    active: String,
    #[serde(default)]
    sub: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct UnitFileRow {
    unit_file: Option<String>,
    state: Option<String>,
}

fn parse_plain_unit(line: &str) -> Option<UnitRow> {
    let line = line.trim_start_matches(['●', '*', ' ']).trim();
    if line.is_empty() {
        return None;
    }
    let mut parts = line.split_whitespace();
    let (Some(unit), Some(load), Some(active), Some(sub)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return None;
    };
    Some(UnitRow {
        unit: unit.to_string(),
        load: load.to_string(),
        active: active.to_string(),
        sub: sub.to_string(),
        description: parts.collect::<Vec<_>>().join(" "),
    })
}
