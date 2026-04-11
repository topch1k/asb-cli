use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{bail, Result};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Wrap},
    Frame, Terminal,
};

use asb_core::{connection, info, message::build_message, queue, topic};

use crate::config::AppConfig;
use crate::template;

// ---------------------------------------------------------------------------
// Connection helper
// ---------------------------------------------------------------------------

/// Run an async block with an AMQP connection/session, always cleaning up
/// both the session and connection regardless of whether the block succeeds.
/// The body is evaluated inside an inner async block so that `?` does not
/// bypass cleanup.
macro_rules! with_connection {
    ($conn_str:expr, |$session:ident| $body:expr) => {{
        let conn_config = connection::parse_connection_string($conn_str)?;
        let (mut _connection, mut $session) = connection::connect(&conn_config).await?;
        let result: Result<_> = async { $body }.await;
        let _ = $session.end().await;
        let _ = _connection.close().await;
        result
    }};
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const REQUIRED_MARKER: &str = " (required)";
const INVALID_JSON_MARKER: &str = " (invalid JSON)";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum Operation {
    QueueSend,
    QueueReceive,
    QueuePeek,
    QueueInfo,
    TopicSend,
    TopicReceive,
    TopicPeek,
    TopicListSubscriptions,
    TopicInfo,
    TemplateList,
    TemplateShow,
}

impl Operation {
    fn title(&self) -> &str {
        match self {
            Self::QueueSend => "Queue › Send",
            Self::QueueReceive => "Queue › Receive",
            Self::QueuePeek => "Queue › Peek",
            Self::QueueInfo => "Queue › Info",
            Self::TopicSend => "Topic › Send",
            Self::TopicReceive => "Topic › Receive",
            Self::TopicPeek => "Topic › Peek",
            Self::TopicListSubscriptions => "Topic › List Subscriptions",
            Self::TopicInfo => "Topic › Info",
            Self::TemplateList => "Template › List",
            Self::TemplateShow => "Template › Show",
        }
    }

    fn parent_screen(&self) -> Screen {
        match self {
            Self::QueueSend | Self::QueueReceive | Self::QueuePeek | Self::QueueInfo => {
                Screen::QueueMenu
            }
            Self::TopicSend
            | Self::TopicReceive
            | Self::TopicPeek
            | Self::TopicListSubscriptions
            | Self::TopicInfo => Screen::TopicMenu,
            Self::TemplateList | Self::TemplateShow => Screen::TemplateMenu,
        }
    }
}

enum OperationOutput {
    Text(String),
    Messages(Vec<String>),
}

enum Screen {
    MainMenu,
    QueueMenu,
    TopicMenu,
    TemplateMenu,
    InputForm(Operation),
    Executing(Operation),
    ResultView {
        text: String,
        is_error: bool,
    },
    MessageListView {
        messages: Vec<String>,
        selected: HashSet<usize>,
        cursor: usize,
        scroll_offset: usize,
    },
}

struct FormField {
    label: String,
    value: String,
    required: bool,
    is_bool: bool,
    /// When true, the field value must be valid JSON (validated on submit).
    is_json: bool,
    /// When non-empty, the field is a selector: the user picks from these
    /// options instead of typing free-form text.  `value` holds the currently
    /// selected option (or "" for "(none)").
    options: Vec<String>,
    /// Index into `options` (0 = "(none)" sentinel, 1.. = real options).
    selected_option: usize,
    /// Byte-offset cursor position within `value` for text fields.
    /// Unused for boolean and selector fields.
    cursor_pos: usize,
}

impl FormField {
    fn text(label: &str, required: bool) -> Self {
        Self {
            label: label.to_string(),
            value: String::new(),
            required,
            is_bool: false,
            is_json: false,
            options: Vec::new(),
            selected_option: 0,
            cursor_pos: 0,
        }
    }

    /// A text field whose non-empty value must be valid JSON.
    fn json(label: &str) -> Self {
        Self {
            label: label.to_string(),
            value: String::new(),
            required: false,
            is_bool: false,
            is_json: true,
            options: Vec::new(),
            selected_option: 0,
            cursor_pos: 0,
        }
    }

    fn toggle(label: &str) -> Self {
        Self {
            label: label.to_string(),
            value: "false".to_string(),
            required: false,
            is_bool: true,
            is_json: false,
            options: Vec::new(),
            selected_option: 0,
            cursor_pos: 0,
        }
    }

    /// A selector field that lets the user pick from a pre-loaded list.
    /// The first logical choice is "(none)" (index 0), followed by the
    /// supplied options.
    fn selector(label: &str, options: Vec<String>) -> Self {
        Self {
            label: label.to_string(),
            value: String::new(),
            required: false,
            is_bool: false,
            is_json: false,
            options,
            selected_option: 0,
            cursor_pos: 0,
        }
    }

    fn is_selector(&self) -> bool {
        !self.options.is_empty()
    }

    fn is_toggled(&self) -> bool {
        self.value == "true"
    }

    fn toggle_value(&mut self) {
        self.value = if self.is_toggled() { "false" } else { "true" }.to_string();
    }

    /// Cycle to the next option in a selector field.
    fn select_next(&mut self) {
        if self.options.is_empty() {
            return;
        }
        // total choices = options.len() + 1  (the +1 is for "(none)")
        let total = self.options.len() + 1;
        self.selected_option = (self.selected_option + 1) % total;
        self.sync_selector_value();
    }

    /// Cycle to the previous option in a selector field.
    fn select_prev(&mut self) {
        if self.options.is_empty() {
            return;
        }
        let total = self.options.len() + 1;
        self.selected_option = if self.selected_option == 0 {
            total - 1
        } else {
            self.selected_option - 1
        };
        self.sync_selector_value();
    }

    fn sync_selector_value(&mut self) {
        self.value = if self.selected_option == 0 {
            String::new()
        } else {
            self.options[self.selected_option - 1].clone()
        };
    }

    // Display uses 1-based counter for user-friendliness (e.g. "2/5")
    fn selector_display(&self) -> String {
        let total = self.options.len() + 1;
        let label = if self.selected_option == 0 {
            "(none)".to_string()
        } else {
            self.options[self.selected_option - 1].clone()
        };
        format!("◀ {} ▶  [{}/{}]", label, self.selected_option + 1, total)
    }
}

// ---------------------------------------------------------------------------
// App state
// ---------------------------------------------------------------------------

struct App {
    screen: Screen,
    menu_state: ListState,
    form_fields: Vec<FormField>,
    form_focused: usize,
    result_scroll: u16,
    config: AppConfig,
    template_dir: PathBuf,
    should_quit: bool,
    /// Transient clipboard status message shown in the footer.
    clipboard_status: Option<String>,
}

impl App {
    fn new(config: AppConfig, template_dir: PathBuf) -> Self {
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

    fn menu_items(&self) -> Vec<&'static str> {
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

    fn menu_title(&self) -> &'static str {
        match &self.screen {
            Screen::MainMenu => "Main Menu",
            Screen::QueueMenu => "Queue Operations",
            Screen::TopicMenu => "Topic Operations",
            Screen::TemplateMenu => "Template Operations",
            _ => "",
        }
    }

    // ----- navigation ------------------------------------------------------

    fn navigate_to_menu(&mut self, screen: Screen) {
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

    fn handle_key(&mut self, code: KeyCode) {
        match &self.screen {
            Screen::MainMenu
            | Screen::QueueMenu
            | Screen::TopicMenu
            | Screen::TemplateMenu => self.handle_menu_key(code),
            Screen::InputForm(_) => self.handle_form_key(code),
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

    fn handle_form_key(&mut self, code: KeyCode) {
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

    fn handle_message_list_key(&mut self, code: KeyCode) {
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

    fn copy_selected_messages(&mut self) {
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

    // ----- field access helpers --------------------------------------------

    fn field_value(&self, label_prefix: &str) -> Option<String> {
        self.form_fields
            .iter()
            .find(|f| f.label.starts_with(label_prefix))
            .map(|f| f.value.trim().to_string())
            .filter(|v| !v.is_empty())
    }

    fn bool_field(&self, label: &str) -> bool {
        self.form_fields
            .iter()
            .find(|f| f.label == label)
            .is_some_and(|f| f.is_toggled())
    }

    // ----- operation execution ---------------------------------------------

    async fn execute_current_operation(&self) -> Result<OperationOutput> {
        let op = match self.screen {
            Screen::Executing(ref op) => op.clone(),
            _ => bail!("not in executing state"),
        };
        match op {
            Operation::QueueSend => self.exec_queue_send().await.map(OperationOutput::Text),
            Operation::QueueReceive => self.exec_queue_receive().await,
            Operation::QueuePeek => self.exec_queue_peek().await,
            Operation::QueueInfo => self.exec_queue_info().await.map(OperationOutput::Text),
            Operation::TopicSend => self.exec_topic_send().await.map(OperationOutput::Text),
            Operation::TopicReceive => self.exec_topic_receive().await,
            Operation::TopicPeek => self.exec_topic_peek().await,
            Operation::TopicListSubscriptions => {
                self.exec_topic_list_subs().await.map(OperationOutput::Text)
            }
            Operation::TopicInfo => self.exec_topic_info().await.map(OperationOutput::Text),
            Operation::TemplateList => self.exec_template_list().map(OperationOutput::Text),
            Operation::TemplateShow => self.exec_template_show().map(OperationOutput::Text),
        }
    }

    async fn exec_queue_send(&self) -> Result<String> {
        let queue_name = self.field_value("Queue").unwrap();
        let session = self.field_value("Session");
        let body = self.field_value("Body");
        let tpl = self.field_value("Template");
        let payload = resolve_payload(body, tpl, &self.template_dir)?;

        with_connection!(&self.config.connection_string, |session_amqp| {
            let message = build_message(&payload, session.as_deref())?;
            queue::send_to_queue(&mut session_amqp, &queue_name, message).await?;
            Ok(())
        })?;
        Ok(format!("Message sent to queue '{queue_name}'"))
    }

    async fn exec_queue_receive(&self) -> Result<OperationOutput> {
        let queue_name = self.field_value("Queue").unwrap();
        let session = self.field_value("Session");
        let deadletter = self.bool_field("Dead Letter");
        let count = self.field_value("Count").and_then(|s| s.parse::<u32>().ok());

        let mut messages = Vec::new();
        with_connection!(&self.config.connection_string, |session_amqp| {
            queue::receive_from_queue(
                &mut session_amqp,
                &queue_name,
                session.as_deref(),
                deadletter,
                count,
                |msg| messages.push(msg),
            )
            .await?;
            Ok(())
        })?;

        if messages.is_empty() {
            Ok(OperationOutput::Text("No messages received".to_string()))
        } else {
            Ok(OperationOutput::Messages(messages))
        }
    }

    async fn exec_queue_peek(&self) -> Result<OperationOutput> {
        let queue_name = self.field_value("Queue").unwrap();
        let session = self.field_value("Session");
        let deadletter = self.bool_field("Dead Letter");
        let count = self.field_value("Count").and_then(|s| s.parse::<u32>().ok());

        let mut messages = Vec::new();
        with_connection!(&self.config.connection_string, |session_amqp| {
            queue::peek_queue(
                &mut session_amqp,
                &queue_name,
                session.as_deref(),
                deadletter,
                count,
                |msg| messages.push(msg),
            )
            .await?;
            Ok(())
        })?;

        if messages.is_empty() {
            Ok(OperationOutput::Text("No messages found".to_string()))
        } else {
            Ok(OperationOutput::Messages(messages))
        }
    }

    async fn exec_queue_info(&self) -> Result<String> {
        let queue_name = self.field_value("Queue").unwrap();
        let conn = connection::parse_connection_string(&self.config.connection_string)?;
        let entity = info::get_queue_info(&conn, &queue_name).await?;
        Ok(info::format_entity_info(&entity))
    }

    async fn exec_topic_send(&self) -> Result<String> {
        let topic_name = self.field_value("Topic").unwrap();
        let body = self.field_value("Body");
        let tpl = self.field_value("Template");
        let payload = resolve_payload(body, tpl, &self.template_dir)?;

        with_connection!(&self.config.connection_string, |session_amqp| {
            let message = build_message(&payload, None)?;
            topic::send_to_topic(&mut session_amqp, &topic_name, message).await?;
            Ok(())
        })?;
        Ok(format!("Message sent to topic '{topic_name}'"))
    }

    async fn exec_topic_receive(&self) -> Result<OperationOutput> {
        let topic_name = self.field_value("Topic").unwrap();
        let sub = self.field_value("Subscription").unwrap();
        let deadletter = self.bool_field("Dead Letter");
        let count = self.field_value("Count").and_then(|s| s.parse::<u32>().ok());

        let mut messages = Vec::new();
        with_connection!(&self.config.connection_string, |session_amqp| {
            topic::receive_from_subscription(
                &mut session_amqp,
                &topic_name,
                &sub,
                deadletter,
                count,
                |msg| messages.push(msg),
            )
            .await?;
            Ok(())
        })?;

        if messages.is_empty() {
            Ok(OperationOutput::Text("No messages received".to_string()))
        } else {
            Ok(OperationOutput::Messages(messages))
        }
    }

    async fn exec_topic_peek(&self) -> Result<OperationOutput> {
        let topic_name = self.field_value("Topic").unwrap();
        let sub = self.field_value("Subscription").unwrap();
        let deadletter = self.bool_field("Dead Letter");
        let count = self.field_value("Count").and_then(|s| s.parse::<u32>().ok());

        let mut messages = Vec::new();
        with_connection!(&self.config.connection_string, |session_amqp| {
            topic::peek_subscription(
                &mut session_amqp,
                &topic_name,
                &sub,
                deadletter,
                count,
                |msg| messages.push(msg),
            )
            .await?;
            Ok(())
        })?;

        if messages.is_empty() {
            Ok(OperationOutput::Text("No messages found".to_string()))
        } else {
            Ok(OperationOutput::Messages(messages))
        }
    }

    async fn exec_topic_list_subs(&self) -> Result<String> {
        let topic_name = self.field_value("Topic").unwrap();
        let conn = connection::parse_connection_string(&self.config.connection_string)?;
        let subs = topic::list_subscriptions(&conn, &topic_name).await?;

        if subs.is_empty() {
            Ok(format!("No subscriptions found for topic '{topic_name}'"))
        } else {
            let mut out = format!("Subscriptions for topic '{topic_name}':\n");
            for s in &subs {
                out.push_str(&format!("  - {s}\n"));
            }
            Ok(out)
        }
    }

    async fn exec_topic_info(&self) -> Result<String> {
        let topic_name = self.field_value("Topic").unwrap();
        let sub = self.field_value("Subscription");
        let conn = connection::parse_connection_string(&self.config.connection_string)?;
        let entity = if let Some(sub) = sub {
            info::get_subscription_info(&conn, &topic_name, &sub).await?
        } else {
            info::get_topic_info(&conn, &topic_name).await?
        };
        Ok(info::format_entity_info(&entity))
    }

    fn exec_template_list(&self) -> Result<String> {
        let templates = template::list_templates(&self.template_dir)?;
        if templates.is_empty() {
            Ok(format!(
                "No templates found in {}",
                self.template_dir.display()
            ))
        } else {
            let mut out = String::from("Available templates:\n");
            for t in &templates {
                out.push_str(&format!("  - {t}\n"));
            }
            Ok(out)
        }
    }

    fn exec_template_show(&self) -> Result<String> {
        let name = self.field_value("Name").unwrap();
        let content = template::load_template(&self.template_dir, &name)?;
        let value: serde_json::Value = serde_json::from_str(&content)?;
        Ok(serde_json::to_string_pretty(&value)?)
    }

    // ----- rendering -------------------------------------------------------

    fn render(&mut self, frame: &mut Frame) {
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
            let has_validation_error =
                field.label.ends_with(REQUIRED_MARKER) || field.label.ends_with(INVALID_JSON_MARKER);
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
            let empty = Paragraph::new(" No messages")
                .style(Style::default().fg(Color::DarkGray));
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
                let preview = message_preview(&messages[i], list_area.width.saturating_sub(prefix_width) as usize);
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

    fn footer_hints(&self) -> &str {
        match &self.screen {
            Screen::MainMenu => "↑↓ Navigate  Enter Select  q Quit",
            Screen::QueueMenu | Screen::TopicMenu | Screen::TemplateMenu => {
                "↑↓ Navigate  Enter Select  Esc Back"
            }
            Screen::InputForm(_) => {
                "Tab/↓ Next  Shift+Tab/↑ Prev  ←→ Cursor/Select  Home/End  Space Toggle  Enter Submit  Esc Back"
            }
            Screen::Executing(_) => "Please wait...",
            Screen::ResultView { .. } => "↑↓ Scroll  Esc Back  q Quit",
            Screen::MessageListView { .. } => {
                "↑↓ Navigate  Space Toggle  a Select All  c Copy  Esc Back  q Quit"
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn build_form_fields(op: &Operation, template_dir: &std::path::Path) -> Vec<FormField> {
    // Pre-load available templates for send operations.
    // Silently falls back to empty list if the template directory doesn't
    // exist yet — the user will get an explicit error if they attempt to
    // submit with a template that can't be read.
    let templates = match op {
        Operation::QueueSend | Operation::TopicSend => {
            template::list_templates(template_dir).unwrap_or_default()
        }
        _ => Vec::new(),
    };

    match op {
        Operation::QueueSend => vec![
            FormField::text("Queue", true),
            FormField::text("Session", false),
            FormField::json("Body (JSON)"),
            FormField::selector("Template", templates),
        ],
        Operation::QueueReceive | Operation::QueuePeek => vec![
            FormField::text("Queue", true),
            FormField::text("Session", false),
            FormField::toggle("Dead Letter"),
            FormField::text("Count", false),
        ],
        Operation::QueueInfo => vec![FormField::text("Queue", true)],
        Operation::TopicSend => vec![
            FormField::text("Topic", true),
            FormField::json("Body (JSON)"),
            FormField::selector("Template", templates),
        ],
        Operation::TopicReceive | Operation::TopicPeek => vec![
            FormField::text("Topic", true),
            FormField::text("Subscription", true),
            FormField::toggle("Dead Letter"),
            FormField::text("Count", false),
        ],
        Operation::TopicListSubscriptions => vec![FormField::text("Topic", true)],
        Operation::TopicInfo => vec![
            FormField::text("Topic", true),
            FormField::text("Subscription", false),
        ],
        Operation::TemplateList => vec![],
        Operation::TemplateShow => vec![FormField::text("Name", true)],
    }
}

fn resolve_payload(
    body: Option<String>,
    template_name: Option<String>,
    template_dir: &std::path::Path,
) -> Result<String> {
    match (body, template_name) {
        (Some(b), None) => Ok(b),
        (None, Some(t)) => template::load_template(template_dir, &t),
        (None, None) => bail!("either Body or Template must be provided"),
        (Some(_), Some(_)) => bail!("Body and Template are mutually exclusive"),
    }
}

/// Try to pretty-print a string as JSON; fall back to the raw string.
fn pretty_json(s: &str) -> String {
    serde_json::from_str::<serde_json::Value>(s)
        .ok()
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_else(|| s.to_string())
}

/// Create a short one-line preview of a message, truncated to `max_width`.
fn message_preview(msg: &str, max_width: usize) -> String {
    // Compact single-line representation
    let one_line = if let Ok(val) = serde_json::from_str::<serde_json::Value>(msg) {
        serde_json::to_string(&val).unwrap_or_else(|_| msg.to_string())
    } else {
        msg.to_string()
    };
    // Replace newlines with spaces for preview
    let clean: String = one_line.chars().map(|c| if c == '\n' { ' ' } else { c }).collect();
    if clean.len() <= max_width {
        clean
    } else {
        format!("{}…", &clean[..max_width.saturating_sub(1)])
    }
}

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
                        app.handle_key(key.code);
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
