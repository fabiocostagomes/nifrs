pub mod app;
pub mod export;
mod operacao;
mod plano;
pub mod ui;

use std::path::Path;

use crossterm::event::{self, Event, KeyEventKind};
use nifrs_core::query::Database;

use crate::tui::app::App;

/// Lança a interface terminal interativa (`ratatui`) sobre a base de dados local.
pub fn run_tui(
    db_path: &Path,
    query: Option<String>,
    previstos: bool,
    desde: Option<String>,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let mut app = if previstos {
        let mut app = App::new(&db, None)?;
        app.planner = Some(plano::Planner::new(
            &db,
            query.unwrap_or_default(),
            desde.unwrap_or_default(),
            None,
        ));
        app
    } else {
        App::new(&db, query)?
    };

    let mut terminal = ratatui::init();
    let res = run_event_loop(&mut terminal, &mut app, &db);
    ratatui::restore();
    res
}

fn run_event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    db: &Database,
) -> nifrs_core::error::Result<()> {
    let mut dirty = true;
    loop {
        if app.tick(db) {
            dirty = true;
        }
        if dirty {
            terminal.draw(|frame| ui::render(frame, app))?;
            dirty = false;
        }

        if app.should_quit {
            break;
        }

        // Timeout dinâmico: curto quando há debounce pendente, longo em idle (0 redraws/s em repouso)
        let poll_wait = app.next_poll_timeout();
        if event::poll(poll_wait)? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => {
                    app.handle_key(key, db);
                    dirty = true;
                }
                Event::Resize(_, _) => {
                    dirty = true;
                }
                _ => {}
            }
        }
    }
    Ok(())
}
