use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::Path;

const MAX_SCAN_DIRS: usize = 500;
const MAX_CONF_BYTES: usize = 64 * 1024;
const MAX_CERT_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Serialize)]
pub struct CertInfo {
    pub name: String,
    pub domain: String,
    pub sans: Vec<String>,
    pub ca: Option<String>,
    pub dns_provider: Option<String>,
    pub key_type: String,
    pub is_ecc: bool,
    pub created_at: Option<String>,
    pub next_renew_at: Option<String>,
    pub expires_at: String,
    pub days_remaining: i64,
    pub status: String,
    pub key_file: Option<String>,
    pub fullchain_file: Option<String>,
    pub cert_file: Option<String>,
    pub ca_file: Option<String>,
    pub reload_cmd: Option<String>,
}

pub fn scan_certs(home: &Path) -> Result<Vec<CertInfo>, String> {
    let mut dirs = Vec::new();
    let entries = match std::fs::read_dir(home) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("无法读取 acme.sh 目录 {}: {error}", home.display())),
    };
    for entry in entries.flatten().take(MAX_SCAN_DIRS * 4) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        dirs.push((name, entry.path()));
        if dirs.len() >= MAX_SCAN_DIRS * 4 {
            break;
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));
    dirs.truncate(MAX_SCAN_DIRS);

    let now = Utc::now();
    let mut certs = Vec::new();
    for (name, path) in dirs {
        if let Some(info) = scan_one(&name, &path, now) {
            certs.push(info);
        }
    }
    Ok(certs)
}

pub fn find_cert(home: &Path, name: &str) -> Result<Option<CertInfo>, String> {
    Ok(scan_certs(home)?.into_iter().find(|cert| cert.name == name))
}

fn scan_one(name: &str, dir: &Path, now: DateTime<Utc>) -> Option<CertInfo> {
    let conf_path = find_conf_file(name, dir)?;
    let conf_text = read_limited_string(&conf_path, MAX_CONF_BYTES)?;
    let fields = parse_conf(&conf_text);

    let is_ecc = name.ends_with("_ecc")
        || fields
            .get("Le_Keylength")
            .is_some_and(|value| value.starts_with("ec-") || value.eq_ignore_ascii_case("ecc"));
    let base_domain = name.strip_suffix("_ecc").unwrap_or(name).to_string();
    let domain = fields
        .get("Le_Domain")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or(base_domain);

    let fullchain_path = dir.join("fullchain.cer");
    let cert_bytes = read_limited_bytes(&fullchain_path, MAX_CERT_BYTES)?;
    let expires = parse_first_cert_expiry(&cert_bytes)?;
    let days_remaining = (expires - now).num_days();
    let status = if expires <= now {
        "expired"
    } else if days_remaining <= 30 {
        "expiring"
    } else {
        "valid"
    };

    let key_length = fields.get("Le_Keylength").cloned().unwrap_or_default();
    let key_type = if is_ecc {
        if key_length.starts_with("ec-") {
            key_length
        } else {
            "ecc".to_string()
        }
    } else if key_length.is_empty() {
        "rsa".to_string()
    } else {
        key_length
    };

    let mut sans = Vec::new();
    sans.push(domain.clone());
    if let Some(alt) = fields.get("Le_Alt") {
        for item in alt
            .split(|c: char| c == ',' || c.is_whitespace())
            .map(str::trim)
            .filter(|item| !item.is_empty())
        {
            if !sans.iter().any(|existing: &String| existing == item) {
                sans.push(item.to_string());
            }
        }
    }

    let ca = fields.get("Le_API").map(|value| map_ca(value));
    let dns_provider = fields
        .get("Le_Webroot")
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    let created_at = timestamp_or_text(
        fields.get("Le_CertCreateTime"),
        fields.get("Le_CertCreateTimeStr"),
    );
    let next_renew_at = timestamp_or_text(
        fields.get("Le_NextRenewTime"),
        fields.get("Le_NextRenewTimeStr"),
    );
    let reload_cmd = fields
        .get("Le_ReloadCmd")
        .map(|value| decode_conf_value(value))
        .filter(|value| !value.trim().is_empty());

    Some(CertInfo {
        name: name.to_string(),
        domain,
        sans,
        ca,
        dns_provider,
        key_type,
        is_ecc,
        created_at,
        next_renew_at,
        expires_at: expires.to_rfc3339_opts(SecondsFormat::Secs, true),
        days_remaining,
        status: status.to_string(),
        key_file: field_path(&fields, "Le_RealKeyPath"),
        fullchain_file: field_path(&fields, "Le_RealFullChainPath"),
        cert_file: field_path(&fields, "Le_RealCertPath"),
        ca_file: field_path(&fields, "Le_RealCACertPath"),
        reload_cmd,
    })
}

fn find_conf_file(name: &str, dir: &Path) -> Option<std::path::PathBuf> {
    let exact = dir.join(format!("{name}.conf"));
    if exact.is_file() {
        return Some(exact);
    }
    let base = name.strip_suffix("_ecc").unwrap_or(name);
    let short = dir.join(format!("{base}.conf"));
    if short.is_file() {
        return Some(short);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|ext| ext == "conf") && path.is_file() {
            return Some(path);
        }
    }
    None
}

fn read_limited_bytes(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let mut bytes = Vec::with_capacity(limit.min(8192));
    file.take((limit + 1) as u64).read_to_end(&mut bytes).ok()?;
    if bytes.len() > limit {
        return None;
    }
    Some(bytes)
}

fn read_limited_string(path: &Path, limit: usize) -> Option<String> {
    let bytes = read_limited_bytes(path, limit)?;
    String::from_utf8(bytes).ok()
}

fn field_path(fields: &HashMap<String, String>, key: &str) -> Option<String> {
    fields
        .get(key)
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn map_ca(api: &str) -> String {
    let lower = api.to_lowercase();
    if lower.contains("letsencrypt") {
        "Let's Encrypt".to_string()
    } else if lower.contains("zerossl") {
        "ZeroSSL".to_string()
    } else if lower.contains("buypass") {
        "Buypass".to_string()
    } else if lower.contains("google") {
        "Google Trust Services".to_string()
    } else if lower.contains("ssl.com") {
        "SSL.com".to_string()
    } else {
        api.trim().to_string()
    }
}

fn timestamp_or_text(timestamp: Option<&String>, text: Option<&String>) -> Option<String> {
    if let Some(raw) = timestamp
        && let Ok(secs) = raw.trim().parse::<i64>()
        && let Some(dt) = DateTime::from_timestamp(secs, 0)
    {
        return Some(dt.to_rfc3339_opts(SecondsFormat::Secs, true));
    }
    text.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn parse_conf(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line
            .strip_prefix("export ")
            .map(str::trim_start)
            .unwrap_or(line);
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim();
        map.insert(key.to_string(), unquote_shell(value));
    }
    map
}

fn unquote_shell(value: &str) -> String {
    if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
        let inner = &value[1..value.len() - 1];
        return inner.replace("'\\''", "'");
    }
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        let inner = &value[1..value.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(ch) = chars.next() {
            if ch == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => out.push('\\'),
                }
            } else {
                out.push(ch);
            }
        }
        return out;
    }
    value.to_string()
}

fn decode_conf_value(value: &str) -> String {
    const START: &str = "__ACME_BASE64__START_";
    const END: &str = "__ACME_BASE64__END_";
    if let Some(rest) = value.strip_prefix(START)
        && let Some((b64, _)) = rest.split_once(END)
        && let Some(decoded) = base64_decode(b64)
        && let Ok(text) = String::from_utf8(decoded)
    {
        return text;
    }
    value.to_string()
}

pub fn parse_first_cert_expiry(pem: &[u8]) -> Option<DateTime<Utc>> {
    let text = std::str::from_utf8(pem).ok()?;
    let start = text.find("-----BEGIN CERTIFICATE-----")?;
    let after_start = start + "-----BEGIN CERTIFICATE-----".len();
    let end = text[after_start..].find("-----END CERTIFICATE-----")? + after_start;
    let b64 = &text[after_start..end];
    let der = base64_decode(b64)?;
    parse_cert_not_after(&der)
}

fn parse_cert_not_after(der: &[u8]) -> Option<DateTime<Utc>> {
    let (tag, start, end, _) = read_tlv(der, 0).ok()?;
    if tag != 0x30 || end > der.len() {
        return None;
    }
    let (tbs_tag, tbs_start, tbs_end, _) = read_tlv(der, start).ok()?;
    if tbs_tag != 0x30 || tbs_end > end {
        return None;
    }
    let mut pos = tbs_start;
    let (first_tag, _, _, first_next) = read_tlv(der, pos).ok()?;
    if first_tag == 0xA0 {
        pos = first_next;
    }
    let mut skipped = 0;
    while pos < tbs_end {
        let (tag, child_start, child_end, next) = read_tlv(der, pos).ok()?;
        if next > tbs_end {
            return None;
        }
        if skipped < 3 {
            skipped += 1;
            pos = next;
            continue;
        }
        if tag != 0x30 {
            return None;
        }
        let (_, _, _, second_pos) = read_tlv(der, child_start).ok()?;
        let (time_tag, time_start, time_end, _) = read_tlv(der, second_pos).ok()?;
        if time_end > child_end && time_end > der.len() {
            return None;
        }
        return parse_asn1_time(time_tag, &der[time_start..time_end]);
    }
    None
}

fn read_tlv(data: &[u8], offset: usize) -> Result<(u8, usize, usize, usize), String> {
    if offset + 2 > data.len() {
        return Err("ASN.1 数据不完整".to_string());
    }
    let tag = data[offset];
    if tag & 0x1f == 0x1f {
        return Err("不支持的 ASN.1 标签".to_string());
    }
    let length_byte = data[offset + 1];
    let (length, content_start) = if length_byte < 0x80 {
        (length_byte as usize, offset + 2)
    } else {
        let count = (length_byte & 0x7f) as usize;
        if count == 0 || count > 4 || offset + 2 + count > data.len() {
            return Err("ASN.1 长度无效".to_string());
        }
        let mut length = 0usize;
        for &byte in &data[offset + 2..offset + 2 + count] {
            length = (length << 8) | byte as usize;
        }
        (length, offset + 2 + count)
    };
    let content_end = content_start
        .checked_add(length)
        .ok_or_else(|| "ASN.1 长度溢出".to_string())?;
    if content_end > data.len() {
        return Err("ASN.1 数据越界".to_string());
    }
    Ok((tag, content_start, content_end, content_end))
}

fn parse_asn1_time(tag: u8, bytes: &[u8]) -> Option<DateTime<Utc>> {
    let text = std::str::from_utf8(bytes).ok()?.trim();
    let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
    let (year, rest) = if tag == 0x17 {
        if digits.len() < 10 {
            return None;
        }
        let yy: i32 = digits[0..2].parse().ok()?;
        let year = if yy >= 50 { 1900 + yy } else { 2000 + yy };
        (year, &digits[2..])
    } else if tag == 0x18 {
        if digits.len() < 12 {
            return None;
        }
        let year: i32 = digits[0..4].parse().ok()?;
        (year, &digits[4..])
    } else {
        return None;
    };
    let month: u32 = rest.get(0..2)?.parse().ok()?;
    let day: u32 = rest.get(2..4)?.parse().ok()?;
    let hour: u32 = rest.get(4..6)?.parse().ok()?;
    let minute: u32 = rest.get(6..8)?.parse().ok()?;
    let second: u32 = rest.get(8..10).and_then(|v| v.parse().ok()).unwrap_or(0);
    chrono::NaiveDate::from_ymd_opt(year, month, day)?
        .and_hms_opt(hour, minute, second)?
        .and_utc()
        .into()
}

pub fn base64_decode(input: &str) -> Option<Vec<u8>> {
    let mut output = Vec::with_capacity(input.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits = 0u32;
    for byte in input.bytes() {
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'=' {
            break;
        }
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    Some(output)
}
