//! Bloqueo temporal de puertos. Backend dual: iptables (preferido) o nftables.
//! Requiere root o sudo sin password (-n). En PyrOS el usuario es root soberano.

use std::path::Path;
use std::process::{Command, Output};

const NFT_TABLE: &str = "pyr_ports";

enum Backend {
    Iptables(&'static str),
    Nft(&'static str),
}

fn locate(candidates: &[&'static str]) -> Option<&'static str> {
    for &c in candidates {
        if Path::new(c).exists() {
            return Some(c);
        }
    }
    // Última opción: confiar en PATH si responde a --version.
    let name = candidates[0].rsplit('/').next().unwrap_or(candidates[0]);
    if Command::new(name)
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return Some(name);
    }
    None
}

fn backend() -> anyhow::Result<Backend> {
    if let Some(b) = locate(&["/usr/sbin/iptables", "/sbin/iptables", "iptables"]) {
        return Ok(Backend::Iptables(b));
    }
    if let Some(b) = locate(&["/usr/sbin/nft", "/sbin/nft", "nft"]) {
        return Ok(Backend::Nft(b));
    }
    anyhow::bail!("ni iptables ni nft están instalados en este sistema")
}

/// Ejecuta un binario privilegiado: intento directo (root) y, si falla, sudo -n.
fn run_priv(bin: &str, args: &[&str]) -> anyhow::Result<Output> {
    if let Ok(o) = Command::new(bin).args(args).output() {
        if o.status.success() {
            return Ok(o);
        }
    }
    let mut a = vec!["-n", bin];
    a.extend_from_slice(args);
    let o = Command::new("sudo")
        .args(&a)
        .output()
        .map_err(|e| anyhow::anyhow!("no se pudo ejecutar {bin}: {e}"))?;
    if o.status.success() {
        return Ok(o);
    }
    anyhow::bail!(
        "{bin} falló (¿permisos? corre como root): {}",
        String::from_utf8_lossy(&o.stderr).trim()
    )
}

/// Inserta reglas DROP para TCP y UDP en el puerto dado.
pub fn block(port: u16) -> anyhow::Result<()> {
    match backend()? {
        Backend::Iptables(bin) => {
            let p = port.to_string();
            run_priv(bin, &["-I", "INPUT", "-p", "tcp", "--dport", &p, "-j", "DROP"])?;
            // UDP best-effort: no abortamos el bloqueo TCP ya aplicado.
            let _ = run_priv(bin, &["-I", "INPUT", "-p", "udp", "--dport", &p, "-j", "DROP"]);
            Ok(())
        }
        Backend::Nft(bin) => nft_block(bin, port),
    }
}

/// Elimina las reglas DROP previamente insertadas para el puerto.
pub fn unblock(port: u16) -> anyhow::Result<()> {
    match backend()? {
        Backend::Iptables(bin) => {
            let p = port.to_string();
            let _ = run_priv(bin, &["-D", "INPUT", "-p", "tcp", "--dport", &p, "-j", "DROP"]);
            let _ = run_priv(bin, &["-D", "INPUT", "-p", "udp", "--dport", &p, "-j", "DROP"]);
            Ok(())
        }
        Backend::Nft(bin) => nft_unblock(bin, port),
    }
}

fn nft_block(bin: &str, port: u16) -> anyhow::Result<()> {
    // Tabla/chain dedicadas e idempotentes (no fallan si ya existen).
    run_priv(bin, &["add", "table", "inet", NFT_TABLE])?;
    run_priv(
        bin,
        &[
            "add", "chain", "inet", NFT_TABLE, "input",
            "{ type filter hook input priority 0 ; }",
        ],
    )?;
    let p = port.to_string();
    run_priv(bin, &["add", "rule", "inet", NFT_TABLE, "input", "tcp", "dport", &p, "drop"])?;
    let _ = run_priv(bin, &["add", "rule", "inet", NFT_TABLE, "input", "udp", "dport", &p, "drop"]);
    Ok(())
}

fn nft_unblock(bin: &str, port: u16) -> anyhow::Result<()> {
    // Listar la chain con handles y borrar las reglas que matchean el puerto.
    let out = run_priv(bin, &["-a", "list", "chain", "inet", NFT_TABLE, "input"])?;
    let text = String::from_utf8_lossy(&out.stdout);
    let needle = format!("dport {port} ");
    for line in text.lines() {
        if line.contains(&needle) {
            if let Some(handle) = line.rsplit("# handle ").next().and_then(|h| h.trim().parse::<u64>().ok()) {
                let h = handle.to_string();
                let _ = run_priv(bin, &["delete", "rule", "inet", NFT_TABLE, "input", "handle", &h]);
            }
        }
    }
    Ok(())
}
