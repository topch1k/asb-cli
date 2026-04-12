use std::collections::HashSet;

use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, Paragraph, Wrap},
    Frame,
};

use super::app::App;
use super::clipboard::{message_preview, pretty_json};
use super::form::{INVALID_JSON_MARKER, REQUIRED_MARKER};
use super::types::Screen;

// ---------------------------------------------------------------------------
// Top-level render + sub-screen renderers
// ---------------------------------------------------------------------------

impl App {
    pub(super) fn render(&mut self, frame: &mut Frame) {
        let outer = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // header
                Constraint::Min(0),   // main
                Constraint::Length(3), // footer
            ])
            .split(frame.area());

        // Header
        let header = Paragraph::new(" ASB-CLI Interactive Mode")
            .style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .block(Block::default().borders(Borders::ALL));
        frame.render_widget(header, outer[0]);

        // Main content
        match &self.screen {
            Screen::MainMenu
            | Screen::QueueMenu
            | Screen::TopicMenu
            | Screen::TemplateMenu => self.render_menu(frame, outer[1]),
            Screen::InputForm(_) => self.render_form(frame, outer[1]),
            Screen::Executing(_) => {
                let loading = Paragraph::new(" Executing operation...")
                    .style(Style::default().fg(Color::Yellow))
                    .block(Block::default().borders(Borders::ALL).title("Executing"));
                frame.render_widget(loading, outer[1]);
            }
            Screen::ResultView { text, is_error } => {
                let (title, color) = if *is_error {
                    ("Error", Color::Red)
                } else {
                    ("Result", Color::Green)
                };
                self.render_result(frame, outer[1], text, title, color);
            }
            Screen::MessageListView { .. } => self.render_message_list(frame, outer[1]),
        }

        // Footer
        let footer_text = if let Some(ref status) = self.clipboard_status {
            format!(" {status}")
        } else {
            let hints = self.footer_hints();
            format!(" {hints}")
        };
        let footer_style = if self.clipboard_status.is_some() {
            Style::default().fg(Color::Green)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let footer = Paragraph::new(Line::from(vec![Span::styled(footer_text, footer_style)]))
            .block(Block::default().borders(Borders::ALL));
        frame.render_widget(footer, outer[2]);
    }

    fn render_menu(&mut self, frame: &mut Frame, area: Rect) {
        let labels: Vec<&str> = self.menu_items();
        let title = self.menu_title();

        let items: Vec<ListItem> = labels.iter().map(|i| ListItem::new(*i)).collect();

        let list = List::new(items)
            .block(Block::default().borders(Borders::ALL).title(title))
            .highlight_style(
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▶ ");

        frame.render_stateful_widget(list, area, &mut self.menu_state);
    }

    fn render_form(&self, frame: &mut Frame, area: Rect) {
        let title = match &self.screen {
            Screen::InputForm(op) => op.title(),
            _ => return,
        };

        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if self.form_fields.is_empty() {
            return;
        }

        // Build constraints: one row per field + filler
        let mut constraints: Vec<Constraint> = Vec::new();
        // Top padding
        constraints.push(Constraint::Length(1));
        for _ in &self.form_fields {
            constraints.push(Constraint::Length(1));
        }
        constraints.push(Constraint::Min(0));

        let rows = Layout::default()
            .direction(Direction::Vertical)
            .horizontal_margin(2)
            .constraints(constraints)
            .split(inner);

        for (i, field) in self.form_fields.iter().enumerate() {
            let is_focused = i == self.form_focused;
            let has_validation_error = field.label.ends_with(REQUIRED_MARKER)
                || field.label.ends_with(INVALID_JSON_MARKER);
            let value_style = if is_focused {
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::White)
            };

            let label_style = if has_validation_error {
                Style::default().fg(Color::Red)
            } else {
                Style::default().fg(Color::Gray)
            };

            let req_mark = if field.required { "*" } else { " " };

            let display_value = if field.is_selector() {
                field.selector_display()
            } else if field.is_bool {
                if field.is_toggled() {
                    "[x]".to_string()
                } else {
                    "[ ]".to_string()
                }
            } else if is_focused {
                // Show cursor block at the current cursor_pos
                let before = &field.value[..field.cursor_pos];
                let after = &field.value[field.cursor_pos..];
                if after.is_empty() {
                    format!("{before}█")
                } else {
                    // Replace the character under the cursor with the block
                    let cursor_char_len = after.chars().next().map(|c| c.len_utf8()).unwrap_or(0);
                    let rest = &after[cursor_char_len..];
                    format!("{before}█{rest}")
                }
            } else {
                field.value.clone()
            };

            let line = Line::from(vec![
                Span::styled(
                    format!("{:>16}{} ", field.label, req_mark),
                    label_style,
                ),
                Span::styled(display_value, value_style),
            ]);

            // rows[0] is the top padding, fields start at rows[1]
            frame.render_widget(Paragraph::new(line), rows[i + 1]);
        }
    }

    fn render_result(&self, frame: &mut Frame, area: Rect, text: &str, title: &str, color: Color) {
        let paragraph = Paragraph::new(text.to_string())
            .style(Style::default().fg(color))
            .block(Block::default().borders(Borders::ALL).title(title))
            .wrap(Wrap { trim: false })
            .scroll((self.result_scroll, 0));
        frame.render_widget(paragraph, area);
    }

    fn render_message_list(&mut self, frame: &mut Frame, area: Rect) {
        // We need mutable access to adjust scroll_offset to keep cursor visible.
        let (messages, selected, cursor, scroll_offset) = match &mut self.screen {
            Screen::MessageListView {
                messages,
                selected,
                cursor,
                scroll_offset,
            } => (
                messages as &Vec<String>,
                selected as &HashSet<usize>,
                *cursor,
                scroll_offset,
            ),
            _ => return,
        };

        let selected_count = selected.len();
        let title = format!(
            "Messages ({} total, {} selected)",
            messages.len(),
            selected_count
        );

        let block = Block::default().borders(Borders::ALL).title(title);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if messages.is_empty() {
            let empty =
                Paragraph::new(" No messages").style(Style::default().fg(Color::DarkGray));
            frame.render_widget(empty, inner);
            return;
        }

        // Split inner area: left panel (message list) and right panel (detail)
        let panels = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(40), Constraint::Percentage(60)])
            .split(inner);

        let list_area = panels[0];
        let detail_area = panels[1];

        // Adjust scroll_offset to keep cursor visible
        let visible_height = list_area.height as usize;
        if cursor < *scroll_offset {
            *scroll_offset = cursor;
        } else if cursor >= *scroll_offset + visible_height {
            *scroll_offset = cursor.saturating_sub(visible_height.saturating_sub(1));
        }

        let start = *scroll_offset;
        let end = (start + visible_height).min(messages.len());

        let items: Vec<ListItem> = (start..end)
            .map(|i| {
                let check = if selected.contains(&i) {
                    "[x]"
                } else {
                    "[ ]"
                };
                // Account for "[x] #NNN " prefix width when computing preview width
                let prefix_width = 12;
                let preview = message_preview(
                    &messages[i],
                    list_area.width.saturating_sub(prefix_width) as usize,
                );
                let style = if i == cursor {
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD)
                } else if selected.contains(&i) {
                    Style::default().fg(Color::Cyan)
                } else {
                    Style::default().fg(Color::White)
                };
                ListItem::new(Line::from(vec![
                    Span::styled(format!("{check} #{:<3} ", i + 1), style),
                    Span::styled(preview, style),
                ]))
            })
            .collect();

        let list = List::new(items).block(
            Block::default()
                .borders(Borders::RIGHT)
                .title("Select"),
        );
        frame.render_widget(list, list_area);

        // --- Right panel: detail of focused message ---
        let detail_text = pretty_json(&messages[cursor]);
        let detail = Paragraph::new(detail_text)
            .style(Style::default().fg(Color::Green))
            .wrap(Wrap { trim: false });
        frame.render_widget(detail, detail_area);
    }

    pub(super) fn footer_hints(&self) -> &str {
        match &self.screen {
            Screen::MainMenu => "↑↓ Navigate  Enter Select  q Quit",
            Screen::QueueMenu | Screen::TopicMenu | Screen::TemplateMenu => {
                "↑↓ Navigate  Enter Select  Esc Back"
            }
            Screen::InputForm(_) => {
                "Tab/↓ Next  Shift+Tab/↑ Prev  ←→ Cursor/Select  Ctrl/Cmd+V Paste  Home/End  Space Toggle  Enter Submit  Esc Back"
            }
            Screen::Executing(_) => "Please wait...",
            Screen::ResultView { .. } => "↑↓ Scroll  Esc Back  q Quit",
            Screen::MessageListView { .. } => {
                "↑↓ Navigate  Space Toggle  a Select All  c Copy  Esc Back  q Quit"
            }
        }
    }
}
