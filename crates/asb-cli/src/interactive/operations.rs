use anyhow::{bail, Result};

use asb_core::{connection, info, message::build_message, queue, topic};

use super::app::App;
use super::types::{Operation, OperationOutput, Screen};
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
// Payload resolution
// ---------------------------------------------------------------------------

pub(super) fn resolve_payload(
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

// ---------------------------------------------------------------------------
// Operation dispatch + individual executors
// ---------------------------------------------------------------------------

impl App {
    pub(super) async fn execute_current_operation(&self) -> Result<OperationOutput> {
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
}
