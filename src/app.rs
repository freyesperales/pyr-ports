//! Estado de la aplicación, ordenamiento, filtrado e input.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use crossterm::event::KeyCode;
use ratatui::widgets::TableState;

use crate::{firewall, model, model::PortRow, service};

const AUTO_INTERVAL: Duration = Duration::from_secs(2);
const DEFAULT_BLOCK_SECS: u64 = 60;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Normal,
    Filter,
    BlockDuration,
    ConfirmKill,
    ConfirmStop,
}

#[derive(Clone, Copy, PartialEq)]
pub enum SortKey {
    Port,
    Pid,
    Name,
    Proto,
}

impl SortKey {
    fn next(self) -> Self {
        match self {
            SortKey::Port => SortKey::Pid,
            SortKey::Pid => SortKey::Name,
            SortKey::Name => SortKey::Proto,
            SortKey::Proto => SortKey::Port,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            SortKey::Port => "puerto",
            SortKey::Pid => "pid",
            SortKey::Name => "nombre",
            SortKey::Proto => "proto",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum MsgKind {
    Info,
    Ok,
    Err,
}

pub struct App {
    all: Vec<PortRow>,
    pub rows: Vec<PortRow>,
    pub state: TableState,
    pub mode: Mode,
    pub sort: SortKey,
    pub filter: String,
    pub input: String,
    pub auto: bool,
    pub listen_only: bool,
    pub message: String,
    pub msg_kind: MsgKind,
    pub blocked: HashMap<u16, Instant>,
    /// Servicio systemd del proceso seleccionado (para avisos y para `S`).
    pub pending_unit: Option<String>,
    last_refresh: Instant,
}

impl App {
    pub fn new() -> anyhow::Result<Self> {
        let mut app = App {
            all: Vec::new(),
            rows: Vec::new(),
            state: TableState::default(),
            mode: Mode::Normal,
            sort: SortKey::Port,
            filter: String::new(),
            input: String::new(),
            auto: true,
            listen_only: false,
            message: "l solo-escuchando · / filtrar · s orden · x matar · b bloquear · q salir".into(),
            msg_kind: MsgKind::Info,
            blocked: HashMap::new(),
            pending_unit: None,
            last_refresh: Instant::now(),
        };
        app.refresh();
        if !app.rows.is_empty() {
            app.state.select(Some(0));
        }
        Ok(app)
    }

    pub fn refresh(&mut self) {
        match model::scan() {
            Ok(rows) => {
                self.all = rows;
                self.rebuild();
            }
            Err(e) => self.set_msg(format!("escaneo falló: {e}"), MsgKind::Err),
        }
        self.last_refresh = Instant::now();
    }

    fn active_query(&self) -> &str {
        if self.mode == Mode::Filter {
            &self.input
        } else {
            &self.filter
        }
    }

    fn rebuild(&mut self) {
        let q = self.active_query().to_lowercase();
        let mut v: Vec<PortRow> = self
            .all
            .iter()
            .filter(|r| {
                // Modo "solo escuchando": LISTEN (TCP) o cualquier socket UDP.
                if self.listen_only && r.state != "LISTEN" && r.proto != "UDP" {
                    return false;
                }
                if q.is_empty() {
                    return true;
                }
                r.local_port.to_string().contains(&q)
                    || r.name.to_lowercase().contains(&q)
                    || r.pid.map(|p| p.to_string().contains(&q)).unwrap_or(false)
                    || r.path
                        .as_ref()
                        .map(|p| p.to_string_lossy().to_lowercase().contains(&q))
                        .unwrap_or(false)
                    || r.proto.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();

        match self.sort {
            SortKey::Port => v.sort_by_key(|r| r.local_port),
            SortKey::Pid => v.sort_by_key(|r| r.pid.unwrap_or(u32::MAX)),
            SortKey::Name => v.sort_by(|a, b| {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }),
            SortKey::Proto => v.sort_by(|a, b| {
                a.proto.cmp(b.proto).then(a.local_port.cmp(&b.local_port))
            }),
        }

        self.rows = v;
        self.clamp_selection();
    }

    fn clamp_selection(&mut self) {
        if self.rows.is_empty() {
            self.state.select(None);
        } else {
            let i = self.state.selected().unwrap_or(0).min(self.rows.len() - 1);
            self.state.select(Some(i));
        }
    }

    fn move_by(&mut self, delta: isize) {
        if self.rows.is_empty() {
            return;
        }
        let len = self.rows.len() as isize;
        let cur = self.state.selected().unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, len - 1);
        self.state.select(Some(next as usize));
    }

    fn selected(&self) -> Option<&PortRow> {
        self.state.selected().and_then(|i| self.rows.get(i))
    }

    fn set_msg(&mut self, m: impl Into<String>, k: MsgKind) {
        self.message = m.into();
        self.msg_kind = k;
    }

    /// Segundos restantes de bloqueo para un puerto, si está bloqueado.
    pub fn block_remaining(&self, port: u16) -> Option<u64> {
        self.blocked.get(&port).map(|exp| {
            exp.saturating_duration_since(Instant::now()).as_secs()
        })
    }

    /// Tick periódico: auto-refresh y expiración de bloqueos.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let expired: Vec<u16> = self
            .blocked
            .iter()
            .filter(|(_, &exp)| now >= exp)
            .map(|(&p, _)| p)
            .collect();
        for port in expired {
            let _ = firewall::unblock(port);
            self.blocked.remove(&port);
            self.set_msg(format!("puerto {port} desbloqueado (expiró)"), MsgKind::Info);
        }

        if self.auto && self.last_refresh.elapsed() >= AUTO_INTERVAL {
            self.refresh();
        }
    }

    /// Limpia todos los bloqueos al salir para no dejar el firewall sucio.
    pub fn cleanup(&mut self) {
        for &port in self.blocked.keys() {
            let _ = firewall::unblock(port);
        }
    }

    /// Procesa una tecla. Devuelve true si hay que salir.
    pub fn on_key(&mut self, code: KeyCode) -> bool {
        match self.mode {
            Mode::Normal => self.key_normal(code),
            Mode::Filter => {
                self.key_filter(code);
                false
            }
            Mode::BlockDuration => {
                self.key_block(code);
                false
            }
            Mode::ConfirmKill => {
                self.key_confirm(code);
                false
            }
            Mode::ConfirmStop => {
                self.key_confirm_stop(code);
                false
            }
        }
    }

    fn key_normal(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => return true,
            KeyCode::Up | KeyCode::Char('k') => self.move_by(-1),
            KeyCode::Down | KeyCode::Char('j') => self.move_by(1),
            KeyCode::PageUp => self.move_by(-10),
            KeyCode::PageDown => self.move_by(10),
            KeyCode::Home | KeyCode::Char('g') => self.state.select(Some(0)),
            KeyCode::End | KeyCode::Char('G') => {
                if !self.rows.is_empty() {
                    self.state.select(Some(self.rows.len() - 1));
                }
            }
            KeyCode::Char('r') => {
                self.refresh();
                self.set_msg("refrescado", MsgKind::Ok);
            }
            KeyCode::Char('s') => {
                self.sort = self.sort.next();
                self.rebuild();
                self.set_msg(format!("orden: {}", self.sort.label()), MsgKind::Info);
            }
            KeyCode::Char('a') => {
                self.auto = !self.auto;
                let s = if self.auto { "ON" } else { "OFF" };
                self.set_msg(format!("auto-refresh {s}"), MsgKind::Info);
            }
            KeyCode::Char('l') => {
                self.listen_only = !self.listen_only;
                self.rebuild();
                let s = if self.listen_only { "solo escuchando" } else { "todos" };
                self.set_msg(format!("vista: {s}"), MsgKind::Info);
            }
            KeyCode::Char('/') => {
                self.input = self.filter.clone();
                self.mode = Mode::Filter;
            }
            KeyCode::Char('x') => {
                if let Some(pid) = self.selected().and_then(|r| r.pid) {
                    self.pending_unit = model::systemd_unit(pid);
                    self.mode = Mode::ConfirmKill;
                } else {
                    self.set_msg("sin PID asociado", MsgKind::Err);
                }
            }
            KeyCode::Char('S') => {
                match self.selected().and_then(|r| r.pid) {
                    Some(pid) => match model::systemd_unit(pid) {
                        Some(unit) => {
                            self.pending_unit = Some(unit);
                            self.mode = Mode::ConfirmStop;
                        }
                        None => self
                            .set_msg("no pertenece a un servicio systemd", MsgKind::Info),
                    },
                    None => self.set_msg("sin PID asociado", MsgKind::Err),
                }
            }
            KeyCode::Char('b') => {
                if self.selected().is_some() {
                    self.input.clear();
                    self.mode = Mode::BlockDuration;
                }
            }
            KeyCode::Char('u') => self.unblock_selected(),
            _ => {}
        }
        false
    }

    fn key_filter(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.input.clear();
                self.mode = Mode::Normal;
                self.rebuild();
            }
            KeyCode::Enter => {
                self.filter = self.input.clone();
                self.mode = Mode::Normal;
                self.rebuild();
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.rebuild();
            }
            KeyCode::Char(c) => {
                self.input.push(c);
                self.rebuild();
            }
            _ => {}
        }
    }

    fn key_block(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc => {
                self.input.clear();
                self.mode = Mode::Normal;
            }
            KeyCode::Enter => {
                let secs = if self.input.is_empty() {
                    DEFAULT_BLOCK_SECS
                } else {
                    self.input.parse::<u64>().unwrap_or(DEFAULT_BLOCK_SECS)
                };
                self.input.clear();
                self.mode = Mode::Normal;
                self.block_selected(secs);
            }
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Char(c) if c.is_ascii_digit() => {
                if self.input.len() < 6 {
                    self.input.push(c);
                }
            }
            _ => {}
        }
    }

    fn key_confirm(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.mode = Mode::Normal;
                self.kill_selected();
            }
            _ => self.mode = Mode::Normal,
        }
        self.pending_unit = None;
    }

    fn key_confirm_stop(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                self.mode = Mode::Normal;
                if let Some(unit) = self.pending_unit.take() {
                    match service::stop(&unit) {
                        Ok(()) => {
                            self.set_msg(format!("servicio {unit} detenido"), MsgKind::Ok);
                            self.refresh();
                        }
                        Err(e) => self.set_msg(format!("no se pudo detener: {e}"), MsgKind::Err),
                    }
                }
            }
            _ => {
                self.mode = Mode::Normal;
                self.pending_unit = None;
            }
        }
    }

    fn kill_selected(&mut self) {
        let Some(row) = self.selected() else { return };
        let Some(pid) = row.pid else { return };
        let name = row.name.clone();
        if model::kill(pid) {
            self.set_msg(format!("PID {pid} ({name}) terminado"), MsgKind::Ok);
            self.refresh();
        } else {
            self.set_msg(format!("no se pudo matar PID {pid} (¿permisos?)"), MsgKind::Err);
        }
    }

    fn block_selected(&mut self, secs: u64) {
        let Some(port) = self.selected().map(|r| r.local_port) else { return };
        match firewall::block(port) {
            Ok(()) => {
                self.blocked
                    .insert(port, Instant::now() + Duration::from_secs(secs));
                self.set_msg(format!("puerto {port} bloqueado {secs}s"), MsgKind::Ok);
            }
            Err(e) => self.set_msg(format!("bloqueo falló: {e}"), MsgKind::Err),
        }
    }

    fn unblock_selected(&mut self) {
        let Some(port) = self.selected().map(|r| r.local_port) else { return };
        if !self.blocked.contains_key(&port) {
            self.set_msg(format!("puerto {port} no está bloqueado"), MsgKind::Info);
            return;
        }
        let _ = firewall::unblock(port);
        self.blocked.remove(&port);
        self.set_msg(format!("puerto {port} desbloqueado"), MsgKind::Ok);
    }
}
