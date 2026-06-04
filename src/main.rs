//! pyr-ports — TUI de control de puertos y procesos (Cold Fire / PyrOS).

mod app;
mod firewall;
mod model;
mod service;
mod theme;
mod ui;

use std::io::{self, Stdout};
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use crossterm::execute;
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use app::App;

type Tui = Terminal<CrosstermBackend<Stdout>>;

fn init() -> Result<Tui> {
    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen)?;
    Ok(Terminal::new(CrosstermBackend::new(out))?)
}

fn restore() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn main() -> Result<()> {
    // Modo no-TUI: lista plana a stdout (scriptable / smoke test).
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--list" || a == "-l") {
        return list();
    }

    // Restaurar terminal incluso si hay panic.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = restore();
        hook(info);
    }));

    let mut terminal = init()?;
    let res = run(&mut terminal);
    restore()?;
    if let Err(e) = res {
        eprintln!("pyr-ports error: {e}");
    }
    Ok(())
}

fn list() -> Result<()> {
    let mut rows = model::scan()?;
    rows.sort_by_key(|r| r.local_port);
    println!(
        "{:<5} {:>6} {:>7} {:<18} {:<12} {:<24} RUTA",
        "PROTO", "PUERTO", "PID", "PROCESO", "ESTADO", "DIRECCIÓN"
    );
    for r in rows {
        let pid = r.pid.map(|p| p.to_string()).unwrap_or_else(|| "-".into());
        let path = r
            .path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|| "—".into());
        println!(
            "{:<5} {:>6} {:>7} {:<18} {:<12} {:<24} {}",
            r.proto,
            r.local_port,
            pid,
            truncate(&r.name, 18),
            r.state,
            r.local_addr.to_string(),
            path
        );
    }
    Ok(())
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(n - 1).collect::<String>())
    }
}

fn run(terminal: &mut Tui) -> Result<()> {
    let mut app = App::new()?;
    loop {
        terminal.draw(|f| ui::render(f, &mut app))?;

        if event::poll(Duration::from_millis(250))? {
            if let Event::Key(k) = event::read()? {
                if k.kind == KeyEventKind::Press && app.on_key(k.code) {
                    break;
                }
            }
        }
        app.tick();
    }
    app.cleanup();
    Ok(())
}
