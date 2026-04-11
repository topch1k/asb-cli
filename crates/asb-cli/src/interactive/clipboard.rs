use crossterm::event::KeyCode;

use super::app::App;
use super::types::Screen;

// ---------------------------------------------------------------------------
// Message-list key handling & clipboard
// ---------------------------------------------------------------------------

impl App {
    pub(super) fn handle_message_list_key(&mut self, code: KeyCode) {
        // Clear transient clipboard status on any key except 'c'
        if !matches!(code, KeyCode::Char('c')) {
            self.clipboard_status = None;
        }

        let msg_count = match &self.screen {
            Screen::MessageListView { messages, .. } => messages.len(),
            _ => return,
        };
        if msg_count == 0 {
            if matches!(code, KeyCode::Esc | KeyCode::Char('q')) {
                self.navigate_to_menu(Screen::MainMenu);
            }
            return;
        }

        match code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.navigate_to_menu(Screen::MainMenu);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if let Screen::MessageListView {
                    cursor,
                    scroll_offset,
                    ..
                } = &mut self.screen
                {
                    *cursor = cursor.saturating_sub(1);
                    if *cursor < *scroll_offset {
                        *scroll_offset = *cursor;
                    }
                }
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if let Screen::MessageListView {
                    cursor, messages, ..
                } = &mut self.screen
                {
                    if *cursor < messages.len().saturating_sub(1) {
                        *cursor += 1;
                    }
                }
            }
            KeyCode::Char(' ') => {
                if let Screen::MessageListView {
                    cursor, selected, ..
                } = &mut self.screen
                {
                    let idx = *cursor;
                    if selected.contains(&idx) {
                        selected.remove(&idx);
                    } else {
                        selected.insert(idx);
                    }
                }
            }
            KeyCode::Char('a') => {
                if let Screen::MessageListView {
                    messages, selected, ..
                } = &mut self.screen
                {
                    if selected.len() == messages.len() {
                        selected.clear();
                    } else {
                        *selected = (0..messages.len()).collect();
                    }
                }
            }
            KeyCode::Char('c') => {
                self.copy_selected_messages();
            }
            _ => {}
        }
    }

    pub(super) fn copy_selected_messages(&mut self) {
        let (messages, selected) = match &self.screen {
            Screen::MessageListView {
                messages, selected, ..
            } => (messages, selected),
            _ => return,
        };

        // If nothing explicitly selected, copy the message under cursor
        let indices: Vec<usize> = if selected.is_empty() {
            if let Screen::MessageListView { cursor, .. } = &self.screen {
                vec![*cursor]
            } else {
                return;
            }
        } else {
            let mut sorted: Vec<usize> = selected.iter().copied().collect();
            sorted.sort_unstable();
            sorted
        };

        let content: String = indices
            .iter()
            .filter_map(|&i| messages.get(i))
            .map(|msg| pretty_json(msg))
            .collect::<Vec<_>>()
            .join("\n---\n");

        if content.is_empty() {
            return;
        }

        match arboard::Clipboard::new().and_then(|mut cb| cb.set_text(&content)) {
            Ok(()) => {
                self.clipboard_status = Some(format!(
                    "Copied {} message(s) to clipboard",
                    indices.len()
                ));
            }
            Err(e) => {
                self.clipboard_status = Some(format!("Clipboard error: {e}"));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Try to pretty-print a string as JSON; fall back to the raw string.
pub(super) fn pretty_json(s: &str) -> String {
    serde_json::from_str::<serde_json::Value>(s)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| s.to_string())
}

/// Create a short one-line preview of a message, truncated to `max_width`.
pub(super) fn message_preview(msg: &str, max_width: usize) -> String {
    // Compact single-line representation
    let one_line = if let Ok(val) = serde_json::from_str::<serde_json::Value>(msg) {
        serde_json::to_string(&val).unwrap_or_else(|_| msg.to_string())
    } else {
        msg.to_string()
    };
    // Replace newlines with spaces for preview
    let clean: String = one_line
        .chars()
        .map(|c| if c == '\n' { ' ' } else { c })
        .collect();
    if clean.len() <= max_width {
        clean
    } else {
        format!("{}…", &clean[..max_width.saturating_sub(1)])
    }
}
