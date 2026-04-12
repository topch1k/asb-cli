use std::path::PathBuf;

use crossterm::event::{KeyCode, KeyModifiers};
use ratatui::widgets::ListState;

use super::form::{build_form_fields, FormField, INVALID_JSON_MARKER, REQUIRED_MARKER};
use super::types::{Operation, Screen};
use crate::config::AppConfig;

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

pub(super) struct App {
    pub screen: Screen,
    pub menu_state: ListState,
    pub form_fields: Vec<FormField>,
    pub form_focused: usize,
    pub result_scroll: u16,
    pub config: AppConfig,
    pub template_dir: PathBuf,
    pub should_quit: bool,
    /// Transient clipboard status message shown in the footer.
    pub clipboard_status: Option<String>,
}

impl App {
    pub(super) fn new(config: AppConfig, template_dir: PathBuf) -> Self {
        let mut menu_state = ListState::default();
        menu_state.select(Some(0));
        Self {
            screen: Screen::MainMenu,
            menu_state,
            form_fields: Vec::new(),
            form_focused: 0,
            result_scroll: 0,
            config,
            template_dir,
            should_quit: false,
            clipboard_status: None,
        }
    }

    // ----- menu helpers ----------------------------------------------------

    pub(super) fn menu_items(&self) -> Vec<&'static str> {
        match &self.screen {
            Screen::MainMenu => vec![
                "Queue Operations",
                "Topic Operations",
                "Template Operations",
                "Quit",
            ],
            Screen::QueueMenu => vec!["Send", "Receive", "Peek", "Info", "← Back"],
            Screen::TopicMenu => vec![
                "Send",
                "Receive",
                "Peek",
                "List Subscriptions",
                "Info",
                "← Back",
            ],
            Screen::TemplateMenu => vec!["List", "Show", "← Back"],
            _ => vec![],
        }
    }

    pub(super) fn menu_title(&self) -> &'static str {
        match &self.screen {
            Screen::MainMenu => "Main Menu",
            Screen::QueueMenu => "Queue Operations",
            Screen::TopicMenu => "Topic Operations",
            Screen::TemplateMenu => "Template Operations",
            _ => "",
        }
    }

    // ----- navigation ------------------------------------------------------

    pub(super) fn navigate_to_menu(&mut self, screen: Screen) {
        self.screen = screen;
        self.menu_state.select(Some(0));
        self.clipboard_status = None;
    }

    fn navigate_to_form(&mut self, op: Operation) {
        self.form_fields = build_form_fields(&op, &self.template_dir);
        self.form_focused = 0;
        if self.form_fields.is_empty() {
            self.screen = Screen::Executing(op);
        } else {
            self.screen = Screen::InputForm(op);
        }
    }

    // ----- key handling ----------------------------------------------------

    pub(super) fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        match &self.screen {
            Screen::MainMenu
            | Screen::QueueMenu
            | Screen::TopicMenu
            | Screen::TemplateMenu => self.handle_menu_key(code),
            Screen::InputForm(_) => self.handle_form_key(code, modifiers),
            Screen::ResultView { .. } => self.handle_result_key(code),
            Screen::MessageListView { .. } => self.handle_message_list_key(code),
            Screen::Executing(_) => {}
        }
    }

    fn handle_menu_key(&mut self, code: KeyCode) {
        let count = self.menu_items().len();
        match code {
            KeyCode::Up | KeyCode::Char('k') => {
                let i = self.menu_state.selected().unwrap_or(0);
                let next = if i == 0 { count.saturating_sub(1) } else { i - 1 };
                self.menu_state.select(Some(next));
            }
            KeyCode::Down | KeyCode::Char('j') => {
                let i = self.menu_state.selected().unwrap_or(0);
                let next = if i >= count - 1 { 0 } else { i + 1 };
                self.menu_state.select(Some(next));
            }
            KeyCode::Enter => self.handle_menu_select(),
            KeyCode::Esc => self.handle_menu_back(),
            KeyCode::Char('q') => {
                if matches!(self.screen, Screen::MainMenu) {
                    self.should_quit = true;
                } else {
                    self.handle_menu_back();
                }
            }
            _ => {}
        }
    }

    fn handle_menu_select(&mut self) {
        let sel = self.menu_state.selected().unwrap_or(0);
        match &self.screen {
            Screen::MainMenu => match sel {
                0 => self.navigate_to_menu(Screen::QueueMenu),
                1 => self.navigate_to_menu(Screen::TopicMenu),
                2 => self.navigate_to_menu(Screen::TemplateMenu),
                3 => self.should_quit = true,
                _ => {}
            },
            Screen::QueueMenu => match sel {
                0 => self.navigate_to_form(Operation::QueueSend),
                1 => self.navigate_to_form(Operation::QueueReceive),
                2 => self.navigate_to_form(Operation::QueuePeek),
                3 => self.navigate_to_form(Operation::QueueInfo),
                4 => self.navigate_to_menu(Screen::MainMenu),
                _ => {}
            },
            Screen::TopicMenu => match sel {
                0 => self.navigate_to_form(Operation::TopicSend),
                1 => self.navigate_to_form(Operation::TopicReceive),
                2 => self.navigate_to_form(Operation::TopicPeek),
                3 => self.navigate_to_form(Operation::TopicListSubscriptions),
                4 => self.navigate_to_form(Operation::TopicInfo),
                5 => self.navigate_to_menu(Screen::MainMenu),
                _ => {}
            },
            Screen::TemplateMenu => match sel {
                0 => self.navigate_to_form(Operation::TemplateList),
                1 => self.navigate_to_form(Operation::TemplateShow),
                2 => self.navigate_to_menu(Screen::MainMenu),
                _ => {}
            },
            _ => {}
        }
    }

    fn handle_menu_back(&mut self) {
        match &self.screen {
            Screen::QueueMenu | Screen::TopicMenu | Screen::TemplateMenu => {
                self.navigate_to_menu(Screen::MainMenu);
            }
            _ => {}
        }
    }

    fn handle_form_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        // Clear transient clipboard status on any key except Ctrl+V / Cmd+V
        let is_paste = (modifiers.contains(KeyModifiers::CONTROL)
            || modifiers.contains(KeyModifiers::SUPER))
            && matches!(code, KeyCode::Char('v') | KeyCode::Char('V'));
        if !is_paste {
            self.clipboard_status = None;
        }

        // Handle Ctrl+V / Cmd+V paste for text and JSON fields
        if is_paste {
            if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                if !field.is_bool && !field.is_selector() {
                    match arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
                        Ok(text) if !text.is_empty() => {
                            field.value.insert_str(field.cursor_pos, &text);
                            field.cursor_pos += text.len();
                            self.clipboard_status =
                                Some("Pasted from clipboard".to_string());
                        }
                        Ok(_) => {
                            self.clipboard_status =
                                Some("Clipboard is empty".to_string());
                        }
                        Err(e) => {
                            self.clipboard_status =
                                Some(format!("Clipboard error: {e}"));
                        }
                    }
                }
            }
            return;
        }

        match code {
            KeyCode::Esc => {
                if let Screen::InputForm(ref op) = self.screen {
                    let parent = op.parent_screen();
                    self.navigate_to_menu(parent);
                }
            }
            KeyCode::Tab | KeyCode::Down => {
                if self.form_focused < self.form_fields.len().saturating_sub(1) {
                    self.form_focused += 1;
                }
            }
            KeyCode::BackTab | KeyCode::Up => {
                self.form_focused = self.form_focused.saturating_sub(1);
            }
            KeyCode::Left => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if field.is_selector() {
                        field.select_prev();
                    } else if !field.is_bool && field.cursor_pos > 0 {
                        // Move cursor one character to the left
                        let prev = field.value[..field.cursor_pos]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        field.cursor_pos = prev;
                    }
                }
            }
            KeyCode::Right => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if field.is_selector() {
                        field.select_next();
                    } else if !field.is_bool && field.cursor_pos < field.value.len() {
                        // Move cursor one character to the right
                        let next = field.value[field.cursor_pos..]
                            .chars()
                            .next()
                            .map(|c| field.cursor_pos + c.len_utf8())
                            .unwrap_or(field.value.len());
                        field.cursor_pos = next;
                    }
                }
            }
            KeyCode::Home => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if !field.is_bool && !field.is_selector() {
                        field.cursor_pos = 0;
                    }
                }
            }
            KeyCode::End => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if !field.is_bool && !field.is_selector() {
                        field.cursor_pos = field.value.len();
                    }
                }
            }
            KeyCode::Enter => self.submit_form(),
            KeyCode::Char(' ') => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if field.is_selector() {
                        field.select_next();
                    } else if field.is_bool {
                        field.toggle_value();
                    } else {
                        field.value.insert(field.cursor_pos, ' ');
                        field.cursor_pos += 1;
                    }
                }
            }
            KeyCode::Char(c) => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if !field.is_bool && !field.is_selector() {
                        field.value.insert(field.cursor_pos, c);
                        field.cursor_pos += c.len_utf8();
                    }
                }
            }
            KeyCode::Backspace => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if !field.is_bool && !field.is_selector() && field.cursor_pos > 0 {
                        // Find the byte index of the character just before cursor
                        let prev = field.value[..field.cursor_pos]
                            .char_indices()
                            .next_back()
                            .map(|(i, _)| i)
                            .unwrap_or(0);
                        field.value.drain(prev..field.cursor_pos);
                        field.cursor_pos = prev;
                    }
                }
            }
            KeyCode::Delete => {
                if let Some(field) = self.form_fields.get_mut(self.form_focused) {
                    if !field.is_bool
                        && !field.is_selector()
                        && field.cursor_pos < field.value.len()
                    {
                        let next = field.value[field.cursor_pos..]
                            .chars()
                            .next()
                            .map(|c| field.cursor_pos + c.len_utf8())
                            .unwrap_or(field.value.len());
                        field.value.drain(field.cursor_pos..next);
                    }
                }
            }
            _ => {}
        }
    }

    fn submit_form(&mut self) {
        // Clear any previous validation markers
        for field in &mut self.form_fields {
            if let Some(label) = field.label.strip_suffix(REQUIRED_MARKER) {
                field.label = label.into();
            } else if let Some(label) = field.label.strip_suffix(INVALID_JSON_MARKER) {
                field.label = label.into();
            }
        }

        // Validate required fields and mark missing ones
        let mut first_invalid = None;
        for (index, field) in self.form_fields.iter_mut().enumerate() {
            if field.required && field.value.trim().is_empty() {
                if !field.label.ends_with(REQUIRED_MARKER) {
                    field.label.push_str(REQUIRED_MARKER);
                }
                if first_invalid.is_none() {
                    first_invalid = Some(index);
                }
            }
        }

        // Validate JSON fields (non-empty values must be valid JSON)
        for (index, field) in self.form_fields.iter_mut().enumerate() {
            if field.is_json && !field.value.trim().is_empty() {
                if serde_json::from_str::<serde_json::Value>(field.value.trim()).is_err() {
                    if !field.label.ends_with(INVALID_JSON_MARKER) {
                        field.label.push_str(INVALID_JSON_MARKER);
                    }
                    if first_invalid.is_none() {
                        first_invalid = Some(index);
                    }
                }
            }
        }

        if let Some(index) = first_invalid {
            self.form_focused = index;
            return;
        }

        if let Screen::InputForm(ref op) = self.screen {
            let op = op.clone();
            self.screen = Screen::Executing(op);
        }
    }

    fn handle_result_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Esc | KeyCode::Char('q') => {
                self.navigate_to_menu(Screen::MainMenu);
            }
            KeyCode::Up | KeyCode::Char('k') => {
                self.result_scroll = self.result_scroll.saturating_sub(1);
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.result_scroll = self.result_scroll.saturating_add(1);
            }
            _ => {}
        }
    }

    // ----- field access helpers --------------------------------------------

    pub(super) fn field_value(&self, label_prefix: &str) -> Option<String> {
        self.form_fields
            .iter()
            .find(|f| f.label.starts_with(label_prefix))
            .map(|f| f.value.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    pub(super) fn bool_field(&self, label: &str) -> bool {
        self.form_fields
            .iter()
            .find(|f| f.label == label)
            .is_some_and(|f| f.is_toggled())
    }
}
