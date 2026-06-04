//! Escaneo nativo de sockets vía /proc (sin dependencias frágiles).
//! Mapea socket -> inode -> PID -> proceso (nombre + ruta).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::PathBuf;

#[derive(Clone)]
pub struct PortRow {
    pub proto: &'static str,
    pub local_addr: IpAddr,
    pub local_port: u16,
    pub pid: Option<u32>,
    pub name: String,
    pub path: Option<PathBuf>,
    pub state: String,
}

struct Raw {
    proto: &'static str,
    addr: IpAddr,
    port: u16,
    state: String,
    inode: u64,
}

/// Lista todos los sockets TCP/UDP (v4 + v6) con su proceso asociado.
///
/// Estrategia eficiente: primero parsea los sockets (barato), junta el conjunto
/// de inodes que realmente hay que resolver, y solo entonces recorre /proc para
/// mapear inode->pid, cortando apenas estén todos.
pub fn scan() -> anyhow::Result<Vec<PortRow>> {
    let mut raw: Vec<Raw> = Vec::new();
    let mut needed: HashSet<u64> = HashSet::new();

    for (path, proto, v6) in [
        ("/proc/net/tcp", "TCP", false),
        ("/proc/net/tcp6", "TCP", true),
        ("/proc/net/udp", "UDP", false),
        ("/proc/net/udp6", "UDP", true),
    ] {
        parse_net(path, proto, v6, &mut raw, &mut needed);
    }

    let inode_to_pid = resolve_pids(&needed);

    let mut name_cache: HashMap<u32, (String, Option<PathBuf>)> = HashMap::new();
    let rows = raw
        .into_iter()
        .map(|r| {
            let pid = inode_to_pid.get(&r.inode).copied();
            let (name, exe) = match pid {
                Some(p) => name_cache
                    .entry(p)
                    .or_insert_with(|| (proc_name(p), proc_exe(p)))
                    .clone(),
                None => ("?".to_string(), None),
            };
            PortRow {
                proto: r.proto,
                local_addr: r.addr,
                local_port: r.port,
                pid,
                name,
                path: exe,
                state: r.state,
            }
        })
        .collect();
    Ok(rows)
}

/// Mata un proceso por PID (SIGKILL). Devuelve true si tuvo éxito.
pub fn kill(pid: u32) -> bool {
    unsafe { libc::kill(pid as libc::pid_t, libc::SIGKILL) == 0 }
}

/// Detecta el servicio systemd dueño del PID leyendo /proc/<pid>/cgroup.
/// Ej: "0::/system.slice/ollama.service" -> Some("ollama.service").
pub fn systemd_unit(pid: u32) -> Option<String> {
    let content = fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()?;
    for line in content.lines() {
        let path = line.rsplit("::").next().unwrap_or(line);
        for seg in path.split('/').rev() {
            if seg.ends_with(".service") {
                return Some(seg.to_string());
            }
        }
    }
    None
}

fn parse_net(
    path: &str,
    proto: &'static str,
    v6: bool,
    out: &mut Vec<Raw>,
    needed: &mut HashSet<u64>,
) {
    let Ok(content) = fs::read_to_string(path) else {
        return;
    };
    for line in content.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        // sl local rem st tx_rx tr_tm retr uid timeout inode ...
        if f.len() < 10 {
            continue;
        }
        let Some((addr, port)) = parse_addr(f[1], v6) else {
            continue;
        };
        let state = if proto == "TCP" {
            tcp_state(f[3])
        } else {
            "-".to_string()
        };
        let inode: u64 = f[9].parse().unwrap_or(0);
        if inode != 0 {
            needed.insert(inode);
        }
        out.push(Raw {
            proto,
            addr,
            port,
            state,
            inode,
        });
    }
}

/// Recorre /proc/<pid>/fd buscando solo los inodes que necesitamos; corta
/// apenas los encuentra a todos.
fn resolve_pids(needed: &HashSet<u64>) -> HashMap<u64, u32> {
    let mut map = HashMap::new();
    if needed.is_empty() {
        return map;
    }
    let Ok(entries) = fs::read_dir("/proc") else {
        return map;
    };
    for entry in entries.flatten() {
        if map.len() >= needed.len() {
            break; // todos resueltos
        }
        let fname = entry.file_name();
        let Some(pid) = fname.to_str().and_then(|s| s.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(fds) = fs::read_dir(format!("/proc/{pid}/fd")) else {
            continue; // sin permiso (otro usuario) -> se omite
        };
        for fd in fds.flatten() {
            if let Ok(target) = fs::read_link(fd.path()) {
                if let Some(inode) = socket_inode(&target.to_string_lossy()) {
                    if needed.contains(&inode) {
                        map.insert(inode, pid);
                    }
                }
            }
        }
    }
    map
}

fn socket_inode(link: &str) -> Option<u64> {
    let rest = link.strip_prefix("socket:[")?;
    rest.strip_suffix(']')?.parse().ok()
}

fn proc_name(pid: u32) -> String {
    fs::read_to_string(format!("/proc/{pid}/comm"))
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|_| "?".to_string())
}

fn proc_exe(pid: u32) -> Option<PathBuf> {
    fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// "0100007F:1F90" -> (127.0.0.1, 8080). Las direcciones van en little-endian.
fn parse_addr(field: &str, v6: bool) -> Option<(IpAddr, u16)> {
    let (addr_hex, port_hex) = field.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let ip = if v6 {
        parse_v6(addr_hex)?
    } else {
        let raw = u32::from_str_radix(addr_hex, 16).ok()?;
        IpAddr::V4(Ipv4Addr::from(raw.to_le_bytes()))
    };
    Some((ip, port))
}

fn parse_v6(hex: &str) -> Option<IpAddr> {
    if hex.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for i in 0..16 {
        bytes[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    // El kernel almacena cada palabra de 32 bits en little-endian.
    for w in 0..4 {
        bytes[w * 4..w * 4 + 4].reverse();
    }
    Some(IpAddr::V6(Ipv6Addr::from(bytes)))
}

fn tcp_state(hex: &str) -> String {
    match hex {
        "01" => "ESTABLISHED",
        "02" => "SYN_SENT",
        "03" => "SYN_RECV",
        "04" => "FIN_WAIT1",
        "05" => "FIN_WAIT2",
        "06" => "TIME_WAIT",
        "07" => "CLOSE",
        "08" => "CLOSE_WAIT",
        "09" => "LAST_ACK",
        "0A" => "LISTEN",
        "0B" => "CLOSING",
        _ => "?",
    }
    .to_string()
}
