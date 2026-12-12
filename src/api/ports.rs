use crate::errors::AppError;
use crate::state::SharedState;
use axum::{Json, Router, extract::Query, routing::get};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, Ipv6Addr};

pub fn routes() -> Router<SharedState> {
    Router::new().route("/api/system/ports", get(list_ports))
}

#[derive(Debug, Deserialize)]
struct PortQuery {
    proto: Option<String>,
    q: Option<String>,
}

struct Socket {
    protocol: &'static str,
    local_addr: String,
    port: u16,
    state: &'static str,
    inode: u64,
}

async fn list_ports(Query(query): Query<PortQuery>) -> Result<Json<Value>, AppError> {
    let proto = match query.proto.as_deref() {
        None | Some("") => None,
        Some("tcp") => Some("tcp"),
        Some("udp") => Some("udp"),
        Some(_) => return Err(AppError::bad_request("协议只能是 tcp 或 udp")),
    };
    let keyword = query
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);

    let mut sockets = Vec::new();
    if proto.is_none_or(|p| p == "tcp") {
        sockets.extend(read_sockets("tcp", "/proc/net/tcp", "0A", "LISTEN"));
        sockets.extend(read_sockets("tcp", "/proc/net/tcp6", "0A", "LISTEN"));
    }
    if proto.is_none_or(|p| p == "udp") {
        sockets.extend(read_sockets("udp", "/proc/net/udp", "07", "UNCONN"));
        sockets.extend(read_sockets("udp", "/proc/net/udp6", "07", "UNCONN"));
    }

    let wanted: HashSet<u64> = sockets.iter().map(|s| s.inode).collect();
    let owners = socket_owners(&wanted);

    let mut rows: Vec<(&Socket, Option<&(u32, String)>)> = sockets
        .iter()
        .map(|s| (s, owners.get(&s.inode)))
        .filter(|(s, owner)| match keyword.as_deref() {
            None => true,
            Some(k) if k.chars().all(|c| c.is_ascii_digit()) => {
                s.port.to_string() == k || owner.is_some_and(|(pid, _)| pid.to_string() == k)
            }
            Some(k) => owner.is_some_and(|(_, name)| name.to_lowercase().contains(k)),
        })
        .collect();
    rows.sort_by_key(|(s, _)| (s.port, s.protocol));

    let ports: Vec<Value> = rows
        .iter()
        .map(|(s, owner)| {
            json!({
                "protocol": s.protocol,
                "local_addr": s.local_addr,
                "port": s.port,
                "state": s.state,
                "pid": owner.map(|(pid, _)| *pid),
                "process_name": owner.map(|(_, name)| name.clone()),
            })
        })
        .collect();

    Ok(Json(json!({ "ports": ports })))
}

fn read_sockets(
    protocol: &'static str,
    path: &str,
    want_state: &str,
    state_text: &'static str,
) -> Vec<Socket> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            let (local, state, inode) = (fields.get(1)?, *fields.get(3)?, fields.get(9)?);
            if state != want_state {
                return None;
            }
            let (addr, port) = local.rsplit_once(':')?;
            let inode: u64 = inode.parse().ok()?;
            if inode == 0 {
                return None;
            }
            Some(Socket {
                protocol,
                local_addr: parse_addr(addr)?,
                port: u16::from_str_radix(port, 16).ok()?,
                state: state_text,
                inode,
            })
        })
        .collect()
}

fn parse_addr(hex: &str) -> Option<String> {
    let words: Vec<u32> = (0..hex.len())
        .step_by(8)
        .map(|i| u32::from_str_radix(hex.get(i..i + 8)?, 16).ok())
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_ne_bytes()).collect();
    match bytes.len() {
        4 => Some(Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]).to_string()),
        16 => {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(&bytes);
            Some(Ipv6Addr::from(octets).to_string())
        }
        _ => None,
    }
}

fn socket_owners(wanted: &HashSet<u64>) -> HashMap<u64, (u32, String)> {
    let mut owners = HashMap::new();
    if wanted.is_empty() {
        return owners;
    }
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return owners;
    };
    let mut pids: Vec<u32> = entries
        .flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect();
    pids.sort_unstable();

    for pid in pids {
        let Ok(fds) = std::fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue;
        };
        let mut name: Option<String> = None;
        for fd in fds.flatten() {
            let Ok(target) = std::fs::read_link(fd.path()) else {
                continue;
            };
            let Some(inode) = target
                .to_str()
                .and_then(|t| t.strip_prefix("socket:["))
                .and_then(|t| t.strip_suffix(']'))
                .and_then(|t| t.parse::<u64>().ok())
            else {
                continue;
            };
            if !wanted.contains(&inode) || owners.contains_key(&inode) {
                continue;
            }
            let name = name.get_or_insert_with(|| {
                std::fs::read_to_string(format!("/proc/{pid}/comm"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default()
            });
            owners.insert(inode, (pid, name.clone()));
        }
    }
    owners
}
