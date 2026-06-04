//! Renderizado de la TUI.

use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Cell, Paragraph, Row, Table};

use crate::app::{App, Mode, MsgKind};
use crate::theme;

pub fn render(f: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(1), // título
            Constraint::Min(0),    // tabla
            Constraint::Length(1), // ayuda
            Constraint::Length(1), // mensaje / prompt
        ])
        .split(f.area());

    render_title(f, chunks[0], app);
    render_table(f, chunks[1], app);
    render_help(f, chunks[2]);
    render_status(f, chunks[3], app);
}

fn render_title(f: &mut Frame, area: Rect, app: &App) {
    let mut spans = theme::gradient("portwarden");
    spans.push(Span::styled(
        format!("  ·  {} sockets", app.rows.len()),
        Style::default().fg(theme::DIM),
    ));
    let auto = if app.auto { "auto" } else { "manual" };
    let view = if app.listen_only { "escuchando" } else { "todos" };
    spans.push(Span::styled(
        format!("  ·  {auto}  ·  vista:{view}  ·  orden:{}", app.sort.label()),
        Style::default().fg(theme::DIM),
    ));
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_table(f: &mut Frame, area: Rect, app: &mut App) {
    let header = Row::new(
        ["PROTO", "PUERTO", "PID", "PROCESO", "ESTADO", "DIRECCIÓN", "RUTA"]
            .into_iter()
            .map(|h| Cell::from(h).style(Style::default().fg(theme::BLUE).add_modifier(Modifier::BOLD))),
    )
    .height(1);

    let rows: Vec<Row> = app
        .rows
        .iter()
        .map(|r| {
            let blocked = app.block_remaining(r.local_port);
            let pid = r.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into());
            let path = r
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|| "—".into());

            let state_cell = if let Some(secs) = blocked {
                Cell::from(format!("BLOQ {secs}s")).style(Style::default().fg(theme::DANGER).add_modifier(Modifier::BOLD))
            } else {
                let color = match r.state.as_str() {
                    "LISTEN" => theme::OK,
                    "ESTABLISHED" => theme::FG,
                    _ => theme::DIM,
                };
                Cell::from(r.state.clone()).style(Style::default().fg(color))
            };

            let name_style = if blocked.is_some() {
                Style::default().fg(theme::DANGER)
            } else {
                Style::default().fg(theme::FG)
            };

            Row::new(vec![
                Cell::from(r.proto).style(Style::default().fg(theme::VIOLET)),
                Cell::from(r.local_port.to_string()).style(Style::default().fg(theme::FG).add_modifier(Modifier::BOLD)),
                Cell::from(pid).style(Style::default().fg(theme::DIM)),
                Cell::from(r.name.clone()).style(name_style),
                state_cell,
                Cell::from(r.local_addr.to_string()).style(Style::default().fg(theme::DIM)),
                Cell::from(path).style(Style::default().fg(theme::DIM)),
            ])
        })
        .collect();

    let widths = [
        Constraint::Length(5),
        Constraint::Length(6),
        Constraint::Length(7),
        Constraint::Length(18),
        Constraint::Length(11),
        Constraint::Length(22),
        Constraint::Min(10),
    ];

    let table = Table::new(rows, widths)
        .header(header)
        .column_spacing(1)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(theme::BLUE)),
        )
        .highlight_style(
            Style::default()
                .bg(theme::SEL_BG)
                .fg(theme::FG)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▶ ");

    f.render_stateful_widget(table, area, &mut app.state);
}

fn render_help(f: &mut Frame, area: Rect) {
    let key = |k: &'static str| Span::styled(k, Style::default().fg(theme::BLUE).add_modifier(Modifier::BOLD));
    let txt = |t: &'static str| Span::styled(t, Style::default().fg(theme::DIM));
    let line = Line::from(vec![
        key(" ↑↓"), txt(" mover  "),
        key("/"), txt(" filtrar  "),
        key("s"), txt(" orden  "),
        key("r"), txt(" refrescar  "),
        key("a"), txt(" auto  "),
        key("l"), txt(" escuchando  "),
        key("x"), txt(" matar  "),
        key("S"), txt(" detener-servicio  "),
        key("b"), txt(" bloquear  "),
        key("u"), txt(" desbloquear  "),
        key("q"), txt(" salir"),
    ]);
    f.render_widget(Paragraph::new(line), area);
}

fn render_status(f: &mut Frame, area: Rect, app: &App) {
    let line = match app.mode {
        Mode::Filter => Line::from(vec![
            Span::styled("filtro: ", Style::default().fg(theme::VIOLET)),
            Span::styled(format!("{}_", app.input), Style::default().fg(theme::FG)),
        ]),
        Mode::BlockDuration => {
            let port = app
                .rows
                .get(app.state.selected().unwrap_or(0))
                .map(|r| r.local_port)
                .unwrap_or(0);
            Line::from(vec![
                Span::styled(
                    format!("bloquear puerto {port} por (seg, Enter=60): "),
                    Style::default().fg(theme::VIOLET),
                ),
                Span::styled(format!("{}_", app.input), Style::default().fg(theme::FG)),
            ])
        }
        Mode::ConfirmKill => {
            let (pid, name) = app
                .rows
                .get(app.state.selected().unwrap_or(0))
                .map(|r| (r.pid.unwrap_or(0), r.name.clone()))
                .unwrap_or((0, "?".into()));
            let mut spans = vec![Span::styled(
                format!("¿matar PID {pid} ({name})?  y / n"),
                Style::default().fg(theme::DANGER).add_modifier(Modifier::BOLD),
            )];
            if let Some(unit) = &app.pending_unit {
                spans.push(Span::styled(
                    format!("  ·  OJO: servicio '{unit}' — reaparecerá; usa S para detenerlo"),
                    Style::default().fg(theme::VIOLET),
                ));
            }
            Line::from(spans)
        }
        Mode::ConfirmStop => {
            let unit = app.pending_unit.clone().unwrap_or_else(|| "?".into());
            Line::from(vec![Span::styled(
                format!("¿detener servicio {unit}?  (no reinicia hasta arrancarlo)  y / n"),
                Style::default().fg(theme::DANGER).add_modifier(Modifier::BOLD),
            )])
        }
        Mode::Normal => {
            let color = match app.msg_kind {
                MsgKind::Info => theme::DIM,
                MsgKind::Ok => theme::OK,
                MsgKind::Err => theme::DANGER,
            };
            Line::from(Span::styled(app.message.clone(), Style::default().fg(color)))
        }
    };
    f.render_widget(Paragraph::new(line), area);
}
