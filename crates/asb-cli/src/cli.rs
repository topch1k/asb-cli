use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, Default, ValueEnum)]
pub enum OutputFormat {
    /// Human-readable text output (default)
    #[default]
    Text,
    /// Machine-readable JSON output
    Json,
    /// Tabular output
    Table,
}

#[derive(Parser)]
#[command(name = "asb-cli", about = "Azure Service Bus AMQP 1.0 CLI client")]
pub struct Cli {
    /// Path to config file (default: ~/.asb-cli/config.yaml)
    #[arg(long, global = true)]
    pub config: Option<String>,

    /// Output format
    #[arg(short, long, global = true, value_enum, default_value_t = OutputFormat::Text)]
    pub output: OutputFormat,

    /// Show full message bodies in table output (no truncation)
    #[arg(long, global = true)]
    pub full: bool,

    /// Launch interactive TUI mode
    #[arg(short, long, required_without = "command", conflicts_with = "command")]
    pub interactive: bool,

    #[command(subcommand, required_unless_present = "interactive")]
    pub command: Option<Commands>,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Operations on queues
    Queue {
        #[command(subcommand)]
        action: QueueAction,
    },
    /// Operations on topics
    Topic {
        #[command(subcommand)]
        action: TopicAction,
    },
    /// Manage JSON message templates
    Template {
        #[command(subcommand)]
        action: TemplateAction,
    },
}

#[derive(Subcommand)]
pub enum QueueAction {
    /// Send a message to a queue
    Send {
        /// Queue name
        #[arg(long)]
        queue: String,

        /// Session ID (group_id) for session-aware queues
        #[arg(long)]
        session: Option<String>,

        /// Message body as inline JSON
        #[arg(long, group = "payload")]
        body: Option<String>,

        /// Name of a JSON template file to use as message body
        #[arg(long, group = "payload")]
        template: Option<String>,
    },
    /// Receive (destructive read) messages from a queue
    Receive {
        /// Queue name
        #[arg(long)]
        queue: String,

        /// Session ID to filter by
        #[arg(long)]
        session: Option<String>,

        /// Read from the dead letter queue
        #[arg(long)]
        deadletter: bool,

        /// Number of messages to receive
        #[arg(long)]
        count: Option<u32>,
    },
    /// Peek (non-destructive read) messages from a queue
    Peek {
        /// Queue name
        #[arg(long)]
        queue: String,

        /// Session ID to filter by
        #[arg(long)]
        session: Option<String>,

        /// Peek from the dead letter queue
        #[arg(long)]
        deadletter: bool,

        /// Number of messages to peek (default: 1)
        #[arg(long)]
        count: Option<u32>,
    },
    /// Show queue metadata and message counts
    Info {
        /// Queue name
        #[arg(long)]
        queue: String,
    },
}

#[derive(Subcommand)]
pub enum TopicAction {
    /// Send a message to a topic
    Send {
        /// Topic name
        #[arg(long)]
        topic: String,

        /// Message body as inline JSON
        #[arg(long, group = "payload")]
        body: Option<String>,

        /// Name of a JSON template file to use as message body
        #[arg(long, group = "payload")]
        template: Option<String>,
    },
    /// Receive (destructive read) messages from a topic subscription
    Receive {
        /// Topic name
        #[arg(long)]
        topic: String,

        /// Subscription name
        #[arg(long)]
        subscription: String,

        /// Read from the dead letter queue
        #[arg(long)]
        deadletter: bool,

        /// Number of messages to receive
        #[arg(long)]
        count: Option<u32>,
    },
    /// Peek (non-destructive read) messages from a topic subscription
    Peek {
        /// Topic name
        #[arg(long)]
        topic: String,

        /// Subscription name
        #[arg(long)]
        subscription: String,

        /// Peek from the dead letter queue
        #[arg(long)]
        deadletter: bool,

        /// Number of messages to peek (default: 1)
        #[arg(long)]
        count: Option<u32>,
    },
    /// List subscriptions for a topic
    ListSubscriptions {
        /// Topic name
        #[arg(long)]
        topic: String,
    },
    /// Show topic or subscription metadata and message counts
    Info {
        /// Topic name
        #[arg(long)]
        topic: String,

        /// Subscription name (if omitted, shows topic info)
        #[arg(long)]
        subscription: Option<String>,
    },
}

#[derive(Subcommand)]
pub enum TemplateAction {
    /// List available templates
    List,
    /// Show contents of a template
    Show {
        /// Template name (without .json extension)
        name: String,
    },
}
