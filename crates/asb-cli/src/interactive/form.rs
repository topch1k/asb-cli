use super::types::Operation;
use crate::template;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub(super) const REQUIRED_MARKER: &str = " (required)";
pub(super) const INVALID_JSON_MARKER: &str = " (invalid JSON)";

// ---------------------------------------------------------------------------
// FormField
// ---------------------------------------------------------------------------

pub(super) struct FormField {
    pub label: String,
    pub value: String,
    pub required: bool,
    pub is_bool: bool,
    /// When true, the field value must be valid JSON (validated on submit).
    pub is_json: bool,
    /// When non-empty, the field is a selector: the user picks from these
    /// options instead of typing free-form text.  `value` holds the currently
    /// selected option (or "" for "(none)").
    pub options: Vec<String>,
    /// Index into `options` (0 = "(none)" sentinel, 1.. = real options).
    pub selected_option: usize,
    /// Byte-offset cursor position within `value` for text fields.
    /// Unused for boolean and selector fields.
    pub cursor_pos: usize,
}

impl FormField {
    pub fn text(label: &str, required: bool) -> Self {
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
    pub fn json(label: &str) -> Self {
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

    pub fn toggle(label: &str) -> Self {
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
    pub fn selector(label: &str, options: Vec<String>) -> Self {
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

    pub fn is_selector(&self) -> bool {
        !self.options.is_empty()
    }

    pub fn is_toggled(&self) -> bool {
        self.value == "true"
    }

    pub fn toggle_value(&mut self) {
        self.value = if self.is_toggled() { "false" } else { "true" }.to_string();
    }

    /// Cycle to the next option in a selector field.
    pub fn select_next(&mut self) {
        if self.options.is_empty() {
            return;
        }
        // total choices = options.len() + 1  (the +1 is for "(none)")
        let total = self.options.len() + 1;
        self.selected_option = (self.selected_option + 1) % total;
        self.sync_selector_value();
    }

    /// Cycle to the previous option in a selector field.
    pub fn select_prev(&mut self) {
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
    pub fn selector_display(&self) -> String {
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
// Form builder
// ---------------------------------------------------------------------------

pub(super) fn build_form_fields(op: &Operation, template_dir: &std::path::Path) -> Vec<FormField> {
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
