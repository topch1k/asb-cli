mod cli;
mod config;
mod interactive;
mod output;
mod template;

use anyhow::{bail, Result};
use clap::Parser;

use asb_core::connection;
use asb_core::info;
use asb_core::message::build_message;
use asb_core::queue;
use asb_core::topic;

use crate::cli::{Cli, Commands, OutputFormat, QueueAction, TemplateAction, TopicAction};
use crate::config::{load_config, resolve_template_dir};

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let app_config = load_config(cli.config.as_deref())?;
    let template_dir = resolve_template_dir(&app_config, cli.config.as_deref());

    if cli.interactive {
        if cli.command.is_some() {
            bail!("--interactive cannot be combined with a subcommand");
        }
        return interactive::run_interactive(app_config, template_dir).await;
    }

    let format = cli.output;
    let full = cli.full;

    match cli.command {
        Some(Commands::Queue { action }) => {
            handle_queue(action, &app_config, &template_dir, format, full).await?
        }
        Some(Commands::Topic { action }) => {
            handle_topic(action, &app_config, &template_dir, format, full).await?
        }
        Some(Commands::Template { action }) => handle_template(action, &template_dir, format)?,
        None => bail!("no command provided; use --interactive for interactive mode or provide a subcommand"),
    }

    Ok(())
}

async fn handle_queue(
    action: QueueAction,
    app_config: &config::AppConfig,
    template_dir: &std::path::Path,
    format: OutputFormat,
    full: bool,
) -> Result<()> {
    match action {
        QueueAction::Send {
            queue,
            session,
            body,
            template: tpl,
        } => {
            let payload = resolve_payload(body, tpl, template_dir)?;
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let message = build_message(&payload, session.as_deref())?;
            queue::send_to_queue(&mut session_amqp, &queue, message).await?;

            output::print_status(format, "queue", &queue);

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        QueueAction::Receive {
            queue,
            session,
            deadletter,
            count,
        } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let mut collector = output::MessageCollector::new(format, full);
            queue::receive_from_queue(
                &mut session_amqp,
                &queue,
                session.as_deref(),
                deadletter,
                count,
                |msg| collector.on_message(msg),
            )
            .await?;
            collector.flush();

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        QueueAction::Peek {
            queue,
            session,
            deadletter,
            count,
        } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let mut collector = output::MessageCollector::new(format, full);
            queue::peek_queue(
                &mut session_amqp,
                &queue,
                session.as_deref(),
                deadletter,
                count,
                |msg| collector.on_message(msg),
            )
            .await?;
            collector.flush();

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        QueueAction::Info { queue } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let entity_info = info::get_queue_info(&conn_config, &queue).await?;
            output::print_entity_info(format, &entity_info);
        }
    }
    Ok(())
}

async fn handle_topic(
    action: TopicAction,
    app_config: &config::AppConfig,
    template_dir: &std::path::Path,
    format: OutputFormat,
    full: bool,
) -> Result<()> {
    match action {
        TopicAction::Send {
            topic,
            body,
            template: tpl,
        } => {
            let payload = resolve_payload(body, tpl, template_dir)?;
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let message = build_message(&payload, None)?;
            topic::send_to_topic(&mut session_amqp, &topic, message).await?;

            output::print_status(format, "topic", &topic);

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        TopicAction::Receive {
            topic,
            subscription,
            deadletter,
            count,
        } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let mut collector = output::MessageCollector::new(format, full);
            topic::receive_from_subscription(
                &mut session_amqp,
                &topic,
                &subscription,
                deadletter,
                count,
                |msg| collector.on_message(msg),
            )
            .await?;
            collector.flush();

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        TopicAction::Peek {
            topic,
            subscription,
            deadletter,
            count,
        } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let (mut connection, mut session_amqp) = connection::connect(&conn_config).await?;

            let mut collector = output::MessageCollector::new(format, full);
            topic::peek_subscription(
                &mut session_amqp,
                &topic,
                &subscription,
                deadletter,
                count,
                |msg| collector.on_message(msg),
            )
            .await?;
            collector.flush();

            session_amqp
                .end()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
            connection
                .close()
                .await
                .map_err(|e| asb_core::error::AsbError::Connection(e.to_string()))?;
        }
        TopicAction::ListSubscriptions { topic } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let subscriptions = topic::list_subscriptions(&conn_config, &topic).await?;

            output::print_list(
                format,
                &format!("Subscriptions for topic '{topic}'"),
                &subscriptions,
                &format!("No subscriptions found for topic '{topic}'"),
            );
        }
        TopicAction::Info {
            topic,
            subscription,
        } => {
            let conn_config = connection::parse_connection_string(&app_config.connection_string)?;
            let entity_info = if let Some(sub) = subscription {
                info::get_subscription_info(&conn_config, &topic, &sub).await?
            } else {
                info::get_topic_info(&conn_config, &topic).await?
            };
            output::print_entity_info(format, &entity_info);
        }
    }
    Ok(())
}

fn handle_template(
    action: TemplateAction,
    template_dir: &std::path::Path,
    format: OutputFormat,
) -> Result<()> {
    match action {
        TemplateAction::List => {
            let templates = template::list_templates(template_dir)?;
            output::print_list(
                format,
                "Available templates",
                &templates,
                &format!("No templates found in {}", template_dir.display()),
            );
        }
        TemplateAction::Show { name } => {
            let content = template::load_template(template_dir, &name)?;
            // Pretty-print the JSON
            let value: serde_json::Value = serde_json::from_str(&content)?;
            println!("{}", serde_json::to_string_pretty(&value)?);
        }
    }
    Ok(())
}

fn resolve_payload(
    body: Option<String>,
    template_name: Option<String>,
    template_dir: &std::path::Path,
) -> Result<String> {
    match (body, template_name) {
        (Some(b), None) => Ok(b),
        (None, Some(t)) => template::load_template(template_dir, &t),
        (None, None) => bail!("either --body or --template must be provided"),
        (Some(_), Some(_)) => bail!("--body and --template are mutually exclusive"),
    }
}
