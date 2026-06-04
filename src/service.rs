//! Control de servicios systemd (detener el que reaparece tras matar su PID).
//! Requiere root o sudo sin password (-n).

use std::process::Command;

fn run_priv(args: &[&str]) -> anyhow::Result<()> {
    if let Ok(o) = Command::new("systemctl").args(args).output() {
        if o.status.success() {
            return Ok(());
        }
    }
    let mut a = vec!["-n", "systemctl"];
    a.extend_from_slice(args);
    let o = Command::new("sudo")
        .args(&a)
        .output()
        .map_err(|e| anyhow::anyhow!("no se pudo ejecutar systemctl: {e}"))?;
    if o.status.success() {
        return Ok(());
    }
    anyhow::bail!(
        "systemctl falló (¿permisos? corre como root): {}",
        String::from_utf8_lossy(&o.stderr).trim()
    )
}

/// Detiene un servicio (no se reinicia hasta que se arranque de nuevo).
pub fn stop(unit: &str) -> anyhow::Result<()> {
    run_priv(&["stop", unit])
}
