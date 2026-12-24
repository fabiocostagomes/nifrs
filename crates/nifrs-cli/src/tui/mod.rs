pub mod app;
pub mod export;
pub mod ui;

use std::path::Path;
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use nifrs_core::query::Database;

use crate::tui::app::App;

/// Lança a interface terminal interativa (`ratatui`) sobre a base de dados local.
pub fn run_tui(db_path: &Path, initial_query: Option<String>) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let mut app = App::new(&db, initial_query)?;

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
    loop {
        terminal.draw(|frame| ui::render(frame, app))?;

        if app.should_quit {
            break;
        }

        if event::poll(Duration::from_millis(100))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
        {
            app.handle_key(key, db);
        }
    }
    Ok(())
}
