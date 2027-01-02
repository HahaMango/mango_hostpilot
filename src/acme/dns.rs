use crate::acme::certs::parse_conf;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

const MAX_ACCOUNT_CONF_BYTES: usize = 512 * 1024;

pub struct ProviderField {
    pub env: &'static str,
    pub label: &'static str,
}

pub struct ProviderDef {
    pub id: &'static str,
    pub name: &'static str,
    pub fields: &'static [ProviderField],
}

const FIELDS_ALI: &[ProviderField] = &[
    ProviderField {
        env: "Ali_Key",
        label: "AccessKey ID",
    },
    ProviderField {
        env: "Ali_Secret",
        label: "AccessKey Secret",
    },
];
const FIELDS_DP: &[ProviderField] = &[
    ProviderField {
        env: "DP_Id",
        label: "DNSPod ID",
    },
    ProviderField {
        env: "DP_Key",
        label: "DNSPod Key",
    },
];
const FIELDS_TENCENT: &[ProviderField] = &[
    ProviderField {
        env: "Tencent_SecretId",
        label: "SecretId",
    },
    ProviderField {
        env: "Tencent_SecretKey",
        label: "SecretKey",
    },
];
const FIELDS_CF: &[ProviderField] = &[ProviderField {
    env: "CF_Token",
    label: "API Token",
}];
const FIELDS_HUAWEICLOUD: &[ProviderField] = &[
    ProviderField {
        env: "HUAWEICLOUD_Username",
        label: "用户名",
    },
    ProviderField {
        env: "HUAWEICLOUD_Password",
        label: "密码",
    },
    ProviderField {
        env: "HUAWEICLOUD_DomainName",
        label: "账户名（DomainName）",
    },
];
const FIELDS_AWS: &[ProviderField] = &[
    ProviderField {
        env: "AWS_ACCESS_KEY_ID",
        label: "Access Key ID",
    },
    ProviderField {
        env: "AWS_SECRET_ACCESS_KEY",
        label: "Secret Access Key",
    },
];

pub const PROVIDERS: &[ProviderDef] = &[
    ProviderDef {
        id: "ali",
        name: "阿里云 DNS",
        fields: FIELDS_ALI,
    },
    ProviderDef {
        id: "dp",
        name: "DNSPod（腾讯云）",
        fields: FIELDS_DP,
    },
    ProviderDef {
        id: "tencent",
        name: "腾讯云 DNSPod API",
        fields: FIELDS_TENCENT,
    },
    ProviderDef {
        id: "cf",
        name: "Cloudflare",
        fields: FIELDS_CF,
    },
    ProviderDef {
        id: "huaweicloud",
        name: "华为云 DNS",
        fields: FIELDS_HUAWEICLOUD,
    },
    ProviderDef {
        id: "aws",
        name: "AWS Route 53",
        fields: FIELDS_AWS,
    },
];

pub fn find_provider(id: &str) -> Option<&'static ProviderDef> {
    PROVIDERS.iter().find(|provider| provider.id == id)
}

pub fn account_conf_path(home: &Path) -> std::path::PathBuf {
    home.join("account.conf")
}

pub fn read_account_values(home: &Path) -> Result<HashMap<String, String>, String> {
    let path = account_conf_path(home);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(HashMap::new()),
        Err(error) => return Err(format!("无法读取 {}: {error}", path.display())),
    };
    if text.len() > MAX_ACCOUNT_CONF_BYTES {
        return Err("account.conf 超过大小上限，无法读取".to_string());
    }
    let mut values = parse_conf(&text);
    // acme.sh 用 _saveaccountconf_mutable 写入 SAVED_<KEY>，而 account.conf 被 source 时
    // 不带前缀的 <KEY> 优先级更高；这里按同样规则补齐读取视图。
    for provider in PROVIDERS {
        for field in provider.fields {
            let saved_key = saved_env_key(field.env);
            let has_plain = values
                .get(field.env)
                .is_some_and(|value| !value.trim().is_empty());
            if has_plain {
                continue;
            }
            if let Some(saved) = values.get(&saved_key)
                && !saved.trim().is_empty()
            {
                let saved = saved.clone();
                values.insert(field.env.to_string(), saved);
            }
        }
    }
    Ok(values)
}

fn saved_env_key(env: &str) -> String {
    format!("SAVED_{env}")
}

fn line_defines_provider_key(line: &str, env: &str) -> bool {
    line_defines_key(line, env) || line_defines_key(line, &saved_env_key(env))
}

pub fn provider_configured(provider: &ProviderDef, values: &HashMap<String, String>) -> bool {
    provider.fields.iter().all(|field| {
        values
            .get(field.env)
            .is_some_and(|value| !value.trim().is_empty())
    })
}

pub fn masked_value(value: &str) -> String {
    let chars: Vec<char> = value.chars().collect();
    if chars.len() > 8 {
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        format!("••••{suffix}")
    } else {
        "••••••".to_string()
    }
}

pub fn shell_single_quote(value: &str) -> Result<String, String> {
    if value.is_empty() {
        return Err("凭据值不能为空".to_string());
    }
    if value.chars().any(|c| c.is_control()) {
        return Err("凭据不能包含换行或控制字符".to_string());
    }
    Ok(format!("'{}'", value.replace('\'', "'\\''")))
}

pub fn save_provider(
    home: &Path,
    provider: &ProviderDef,
    values: Option<&HashMap<String, String>>,
) -> Result<(), String> {
    let path = account_conf_path(home);
    if !home.is_dir() {
        return Err(format!("acme.sh 目录不存在: {}", home.display()));
    }
    let existing = match std::fs::read(&path) {
        Ok(bytes) => {
            if bytes.len() > MAX_ACCOUNT_CONF_BYTES {
                return Err("account.conf 超过大小上限，无法修改".to_string());
            }
            String::from_utf8(bytes)
                .map_err(|_| "account.conf 不是有效的 UTF-8 文本".to_string())?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(format!("无法读取 {}: {error}", path.display())),
    };

    let clearing = match values {
        None => true,
        Some(map) => provider.fields.iter().all(|field| {
            map.get(field.env)
                .is_none_or(|value| value.trim().is_empty())
        }),
    };

    let mut lines: Vec<String> = existing.lines().map(str::to_string).collect();

    if clearing {
        for field in provider.fields {
            lines.retain(|line| !line_defines_provider_key(line, field.env));
        }
    } else {
        let map = values.expect("values checked");
        let mut prepared = Vec::with_capacity(provider.fields.len());
        for field in provider.fields {
            let value = map
                .get(field.env)
                .ok_or_else(|| format!("请填写完整的 {} 凭据，或清空全部字段", provider.name))?;
            if value.trim().is_empty() {
                return Err(format!(
                    "请填写完整的 {} 凭据，或清空全部字段",
                    provider.name
                ));
            }
            if value.contains('\n') || value.contains('\r') || value.chars().any(char::is_control) {
                return Err("凭据不能包含换行或控制字符".to_string());
            }
            let quoted = shell_single_quote(value)?;
            prepared.push((
                field.env,
                format!("{}={}", saved_env_key(field.env), quoted),
            ));
        }
        for (env, new_line) in prepared {
            let mut replaced = false;
            let mut next_lines = Vec::with_capacity(lines.len() + 1);
            for line in lines {
                if line_defines_provider_key(&line, env) {
                    if !replaced {
                        next_lines.push(new_line.clone());
                        replaced = true;
                    }
                } else {
                    next_lines.push(line);
                }
            }
            if !replaced {
                next_lines.push(new_line);
            }
            lines = next_lines;
        }
    }

    let mut content = lines.join("\n");
    if !content.is_empty() {
        content.push('\n');
    }
    write_account_conf_atomic(&path, content.as_bytes())
}

fn line_defines_key(line: &str, key: &str) -> bool {
    let trimmed = line.trim_start();
    if trimmed.starts_with('#') {
        return false;
    }
    let trimmed = trimmed
        .strip_prefix("export ")
        .map(str::trim_start)
        .unwrap_or(trimmed);
    match trimmed.strip_prefix(key) {
        Some(rest) => rest.trim_start().starts_with('='),
        None => false,
    }
}

fn write_account_conf_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let Some(file_name) = path.file_name() else {
        return Err(format!("无效的 account.conf 路径 {}", path.display()));
    };
    let mut created = None;
    for attempt in 0..100u32 {
        let candidate = parent.join(format!(
            ".{}.hostpilot.{}.{}.tmp",
            file_name.to_string_lossy(),
            std::process::id(),
            attempt
        ));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&candidate)
        {
            Ok(file) => {
                created = Some((candidate, file));
                break;
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("无法创建 account.conf 临时文件: {error}")),
        }
    }
    let Some((temporary_path, mut file)) = created else {
        return Err(format!("无法在 {} 创建临时文件", parent.display()));
    };
    let written = (|| -> Result<(), String> {
        file.write_all(contents)
            .map_err(|error| format!("无法写入 account.conf 临时文件: {error}"))?;
        file.sync_all()
            .map_err(|error| format!("无法同步 account.conf 临时文件: {error}"))?;
        file.set_permissions(std::fs::Permissions::from_mode(0o600))
            .map_err(|error| format!("无法设置 account.conf 权限: {error}"))?;
        Ok(())
    })();
    drop(file);
    let result = written.and_then(|()| {
        std::fs::rename(&temporary_path, path)
            .map_err(|error| format!("无法替换 account.conf {}: {error}", path.display()))?;
        if let Ok(directory) = std::fs::File::open(parent) {
            let _ = directory.sync_all();
        }
        Ok(())
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary_path);
    }
    result
}
