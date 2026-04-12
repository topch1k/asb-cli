use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::Result;
use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{backend::CrosstermBackend, Terminal};

use super::app::App;
use super::types::{OperationOutput, Screen};
use crate::config::AppConfig;

// ---------------------------------------------------------------------------
// Public entry-point
// ---------------------------------------------------------------------------

pub async fn run_interactive(config: AppConfig, template_dir: PathBuf) -> Result<()> {
    // Setup terminal — roll back on partial failure
    enable_raw_mode()?;

    if let Err(e) = execute!(io::stdout(), EnterAlternateScreen) {
        let _ = disable_raw_mode();
        return Err(e.into());
    }

    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = match Terminal::new(backend) {
        Ok(t) => t,
        Err(e) => {
            let _ = execute!(io::stdout(), LeaveAlternateScreen);
            let _ = disable_raw_mode();
            return Err(e.into());
        }
    };

    // Ensure terminal is restored on panic
    let original_hook = Arc::new(std::panic::take_hook());
    let hook_clone = Arc::clone(&original_hook);
    std::panic::set_hook(Box::new(move |info| {
        let _ = disable_raw_mode();
        let _ = execute!(io::stdout(), LeaveAlternateScreen, crossterm::cursor::Show);
        hook_clone(info);
    }));

    let mut app = App::new(config, template_dir);

    let res: Result<()> = async {
        loop {
            terminal.draw(|f| app.render(f))?;

            if app.should_quit {
                break;
            }

            // If an operation is pending, execute it
            if matches!(app.screen, Screen::Executing(_)) {
                let result = app.execute_current_operation().await;
                app.result_scroll = 0;
                app.clipboard_status = None;
                match result {
                    Ok(OperationOutput::Text(text)) => {
                        app.screen = Screen::ResultView {
                            text,
                            is_error: false,
                        }
                    }
                    Ok(OperationOutput::Messages(messages)) => {
                        app.screen = Screen::MessageListView {
                            messages,
                            selected: HashSet::new(),
                            cursor: 0,
                            scroll_offset: 0,
                        }
                    }
                    Err(e) => {
                        app.screen = Screen::ResultView {
                            text: e.to_string(),
                            is_error: true,
                        }
                    }
                }
                continue;
            }

            // Poll for terminal events
            if event::poll(std::time::Duration::from_millis(100))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press {
                        app.handle_key(key.code, key.modifiers);
                    }
                }
            }
        }

        Ok(())
    }
    .await;

    // Restore original panic hook before cleanup
    let _ = std::panic::take_hook(); // Drop the custom hook (releases its Arc clone)
    if let Ok(hook) = Arc::try_unwrap(original_hook) {
        std::panic::set_hook(hook);
    }

    let cleanup_res: Result<()> = (|| {
        disable_raw_mode()?;
        execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
        terminal.show_cursor()?;
        Ok(())
    })();

    match (res, cleanup_res) {
        (Err(e), _) => Err(e),
        (Ok(()), Err(e)) => Err(e),
        (Ok(()), Ok(())) => Ok(()),
    }
}
