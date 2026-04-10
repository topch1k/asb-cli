use comfy_table::presets::UTF8_FULL;
use comfy_table::{ContentArrangement, Table};

use asb_core::info::EntityInfo;

use crate::cli::OutputFormat;

const TRUNCATE_LEN: usize = 60;

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}...", &s[..max])
    }
}

/// Collects messages during receive/peek and handles streaming vs batched output.
///
/// - Text mode: each message is printed immediately via the callback.
/// - Json/Table modes: messages are buffered, then formatted in `flush()`.
pub struct MessageCollector {
    format: OutputFormat,
    full: bool,
    messages: Vec<String>,
}

impl MessageCollector {
    pub fn new(format: OutputFormat, full: bool) -> Self {
        Self {
            format,
            full,
            messages: Vec::new(),
        }
    }

    /// Callback to pass to core receive/peek functions.
    /// For text mode, prints each message immediately.
    /// For json/table, buffers for later formatting.
    pub fn on_message(&mut self, msg: String) {
        if matches!(self.format, OutputFormat::Text) {
            println!("{msg}");
        } else {
            self.messages.push(msg);
        }
    }

    /// Flush any buffered messages (json/table batch output).
    /// No-op for text mode since messages were already printed.
    pub fn flush(self) {
        if matches!(self.format, OutputFormat::Text) {
            return;
        }
        print_messages(self.format, &self.messages, self.full);
    }
}

/// Print a simple status message (e.g. send confirmations).
pub fn print_status(format: OutputFormat, entity_type: &str, entity_name: &str) {
    match format {
        OutputFormat::Text => {
            println!("Message sent to {entity_type} '{entity_name}'");
        }
        OutputFormat::Json => {
            let obj = serde_json::json!({
                "status": "sent",
                "entity_type": entity_type,
                "entity": entity_name,
            });
            println!("{}", serde_json::to_string_pretty(&obj).unwrap());
        }
        OutputFormat::Table => {
            let mut table = Table::new();
            table
                .load_preset(UTF8_FULL)
                .set_content_arrangement(ContentArrangement::Dynamic)
                .set_header(vec!["Status", "Entity Type", "Entity"])
                .add_row(vec!["sent", entity_type, entity_name]);
            println!("{table}");
        }
    }
}

/// Print received/peeked messages.
///
/// Each entry in `messages` is a JSON string produced by `format_message_output()`.
pub fn print_messages(format: OutputFormat, messages: &[String], full: bool) {
    match format {
        OutputFormat::Text => {
            for msg in messages {
                println!("{msg}");
            }
        }
        OutputFormat::Json => {
            let values: Vec<serde_json::Value> = messages
                .iter()
                .filter_map(|m| serde_json::from_str(m).ok())
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&values).unwrap_or_default()
            );
        }
        OutputFormat::Table => {
            let mut table = Table::new();
            table
                .load_preset(UTF8_FULL)
                .set_content_arrangement(ContentArrangement::Dynamic)
                .set_header(vec!["#", "Message ID", "Session ID", "Body"]);

            for msg in messages {
                let val: serde_json::Value =
                    serde_json::from_str(msg).unwrap_or(serde_json::Value::Null);

                let index = val
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .map(|n| n.to_string())
                    .unwrap_or_default();

                let message_id = val
                    .get("properties")
                    .and_then(|p| p.get("message_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let session_id = val
                    .get("properties")
                    .and_then(|p| p.get("session_id"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();

                let body_raw = val
                    .get("body")
                    .map(|b| {
                        if b.is_string() {
                            b.as_str().unwrap_or("").to_string()
                        } else {
                            serde_json::to_string(b).unwrap_or_default()
                        }
                    })
                    .unwrap_or_default();

                let body = if full {
                    body_raw
                } else {
                    truncate(&body_raw, TRUNCATE_LEN)
                };

                table.add_row(vec![&index, &message_id, &session_id, &body]);
            }

            println!("{table}");
        }
    }
}

/// Print entity info (queue/topic/subscription metadata).
pub fn print_entity_info(format: OutputFormat, info: &EntityInfo) {
    match format {
        OutputFormat::Text => {
            println!("{}", asb_core::info::format_entity_info(info));
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(info).unwrap_or_default());
        }
        OutputFormat::Table => {
            let mut table = Table::new();
            table
                .load_preset(UTF8_FULL)
                .set_content_arrangement(ContentArrangement::Dynamic)
                .set_header(vec!["Property", "Value"]);

            table.add_row(vec!["Name", &info.name]);
            table.add_row(vec!["Status", &info.status]);
            table.add_row(vec!["Size (bytes)", &info.size_in_bytes.to_string()]);
            table.add_row(vec![
                "Active Messages",
                &info.active_message_count.to_string(),
            ]);
            table.add_row(vec![
                "Dead Letter Messages",
                &info.dead_letter_message_count.to_string(),
            ]);
            table.add_row(vec![
                "Scheduled Messages",
                &info.scheduled_message_count.to_string(),
            ]);
            table.add_row(vec![
                "Transfer Messages",
                &info.transfer_message_count.to_string(),
            ]);
            table.add_row(vec![
                "Transfer Dead Letter",
                &info.transfer_dead_letter_message_count.to_string(),
            ]);
            table.add_row(vec!["Created At", &info.created_at]);
            table.add_row(vec!["Updated At", &info.updated_at]);
            table.add_row(vec!["Accessed At", &info.accessed_at]);

            println!("{table}");
        }
    }
}

/// Print a list of strings (subscriptions, templates, etc.).
pub fn print_list(format: OutputFormat, title: &str, items: &[String], empty_msg: &str) {
    match format {
        OutputFormat::Text => {
            if items.is_empty() {
                println!("{empty_msg}");
            } else {
                println!("{title}:");
                for item in items {
                    println!("  - {item}");
                }
            }
        }
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::to_string_pretty(items).unwrap_or_default()
            );
        }
        OutputFormat::Table => {
            if items.is_empty() {
                println!("{empty_msg}");
            } else {
                let mut table = Table::new();
                table
                    .load_preset(UTF8_FULL)
                    .set_content_arrangement(ContentArrangement::Dynamic)
                    .set_header(vec!["Name"]);
                for item in items {
                    table.add_row(vec![item]);
                }
                println!("{table}");
            }
        }
    }
}
