# asb-cli

A command-line tool for Azure Service Bus over AMQP 1.0. Send, receive, and peek messages on queues and topics — with dead-letter queue support, session-aware queues, JSON templates, and continuous listen mode.

Built with [fe2o3-amqp](https://github.com/minghuaw/fe2o3-amqp) and [clap](https://github.com/clap-rs/clap).

## Installation

```sh
# Clone and build
git clone <repo-url> && cd amqp1_cli_client
cargo build --release

# The binary is at target/release/asb-cli
cp target/release/asb-cli /usr/local/bin/
```

## Configuration

Create `~/.asb-cli/config.yaml`:

```yaml
# Connection string from Azure Portal →
#   Service Bus Namespace → Shared access policies → RootManageSharedAccessKey
connection_string: "Endpoint=sb://mynamespace.servicebus.windows.net/;SharedAccessKeyName=RootManageSharedAccessKey;SharedAccessKey=YOUR_KEY_HERE"

# Directory containing JSON template files (relative to config file or absolute)
template_dir: "./templates"

# Default receive/peek timeout in seconds per message
default_timeout_secs: 30
```

Use `--config /path/to/config.yaml` to override the default location.

## Quick start

```sh
# Send inline JSON to a queue
asb-cli queue send --queue orders --body '{"orderId": "123"}'

# Receive one message (destructive)
asb-cli queue receive --queue orders

# Peek without removing
asb-cli queue peek --queue orders

# Send to a topic
asb-cli topic send --topic events --body '{"type": "ping"}'

# Receive from a subscription
asb-cli topic receive --topic events --subscription my-sub
```

## Commands

### Queue operations

#### `queue send`

Send a message to a queue. Provide the payload as inline JSON or from a template.

```sh
# Inline body
asb-cli queue send --queue my-queue --body '{"key": "value"}'

# From a template file
asb-cli queue send --queue my-queue --template order-created

# Session-aware queue
asb-cli queue send --queue my-queue --session session-42 --body '{"key": "value"}'
```

| Flag | Description |
|------|-------------|
| `--queue` | Queue name (required) |
| `--body` | Inline JSON message body |
| `--template` | Template name (without `.json` extension) |
| `--session` | Session ID (`group_id`) for session-aware queues |

> `--body` and `--template` are mutually exclusive.

#### `queue receive`

Destructive read — messages are accepted and removed from the queue.

```sh
# Receive a single message
asb-cli queue receive --queue my-queue

# Receive up to 5 messages
asb-cli queue receive --queue my-queue --count 5

# Listen continuously (Ctrl+C to stop)
asb-cli queue receive --queue my-queue --listen

# Read from the dead letter queue
asb-cli queue receive --queue my-queue --deadletter

# With a custom timeout (seconds per message)
asb-cli queue receive --queue my-queue --timeout 10
```

| Flag | Description |
|------|-------------|
| `--queue` | Queue name (required) |
| `--session` | Filter by session ID |
| `--deadletter` | Read from the dead letter sub-queue |
| `--count N` | Number of messages to receive |
| `--listen` | Continuously receive until interrupted |
| `--timeout N` | Seconds to wait per message (default: 30) |

#### `queue peek`

Non-destructive read — messages are released back to the queue after reading.

```sh
# Peek one message
asb-cli queue peek --queue my-queue

# Peek 3 messages
asb-cli queue peek --queue my-queue --count 3

# Peek the dead letter queue
asb-cli queue peek --queue my-queue --deadletter
```

| Flag | Description |
|------|-------------|
| `--queue` | Queue name (required) |
| `--session` | Filter by session ID |
| `--deadletter` | Peek from the dead letter sub-queue |
| `--count N` | Number of messages to peek (default: 1) |
| `--timeout N` | Seconds to wait per message (default: 30) |

---

### Topic operations

#### `topic send`

Send a message to a topic.

```sh
asb-cli topic send --topic events --body '{"type": "UserSignedUp", "userId": "u-1"}'

asb-cli topic send --topic events --template user-signed-up
```

| Flag | Description |
|------|-------------|
| `--topic` | Topic name (required) |
| `--body` | Inline JSON message body |
| `--template` | Template name (without `.json` extension) |

#### `topic receive`

Destructive read from a topic subscription.

```sh
asb-cli topic receive --topic events --subscription my-sub

asb-cli topic receive --topic events --subscription my-sub --count 10

asb-cli topic receive --topic events --subscription my-sub --listen

asb-cli topic receive --topic events --subscription my-sub --deadletter
```

| Flag | Description |
|------|-------------|
| `--topic` | Topic name (required) |
| `--subscription` | Subscription name (required) |
| `--deadletter` | Read from the subscription's dead letter queue |
| `--count N` | Number of messages to receive |
| `--listen` | Continuously receive until interrupted |
| `--timeout N` | Seconds to wait per message (default: 30) |

#### `topic peek`

Non-destructive read from a topic subscription.

```sh
asb-cli topic peek --topic events --subscription my-sub

asb-cli topic peek --topic events --subscription my-sub --deadletter --count 5
```

| Flag | Description |
|------|-------------|
| `--topic` | Topic name (required) |
| `--subscription` | Subscription name (required) |
| `--deadletter` | Peek from the subscription's dead letter queue |
| `--count N` | Number of messages to peek (default: 1) |
| `--timeout N` | Seconds to wait per message (default: 30) |

#### `topic list-subscriptions`

List all subscriptions on a topic (uses the Service Bus REST/management API).

```sh
asb-cli topic list-subscriptions --topic events
```

---

### Template management

Templates are JSON files stored in the directory specified by `template_dir` in your config. They let you reuse message payloads without typing JSON inline.

#### `template list`

```sh
asb-cli template list
```

Output:
```
Available templates:
  - example
  - order-created
  - user-signed-up
```

#### `template show`

```sh
asb-cli template show example
```

Output:
```json
{
  "eventType": "OrderCreated",
  "orderId": "ORD-12345",
  "customer": {
    "id": "CUST-001",
    "name": "John Doe"
  }
}
```

#### Creating a template

Add a `.json` file to your template directory:

```sh
cat > ~/.asb-cli/templates/my-event.json << 'EOF'
{
  "eventType": "MyEvent",
  "payload": {
    "id": 1,
    "action": "test"
  }
}
EOF
```

Then use it:

```sh
asb-cli queue send --queue my-queue --template my-event
```

## Project structure

```
amqp1_cli_client/
├── Cargo.toml                  # Workspace manifest
├── config.example.yaml         # Sample configuration
├── templates/
│   └── example.json            # Sample message template
├── crates/
│   ├── asb-core/               # Library crate — AMQP logic
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── address.rs      # Queue/subscription/DLQ address building
│   │       ├── connection.rs   # Connection string parsing, AMQP connect, SAS tokens
│   │       ├── error.rs        # Error types
│   │       ├── message.rs      # Message building and output formatting
│   │       ├── queue.rs        # Queue send/receive/peek
│   │       └── topic.rs        # Topic send/receive/peek, list subscriptions
│   └── asb-cli/                # Binary crate — CLI interface
│       └── src/
│           ├── main.rs         # Entry point, command dispatch
│           ├── cli.rs          # clap argument definitions
│           ├── config.rs       # YAML config loading
│           └── template.rs     # Template listing and loading
```

## Local testing with the emulator

The project includes a Docker Compose setup for the [Azure Service Bus emulator](https://learn.microsoft.com/en-us/azure/service-bus-messaging/overview-emulator) so you can test everything locally without an Azure subscription.

### Prerequisites

- [Docker Desktop](https://docs.docker.com/desktop/) running
- `curl` available on your host (used for health checks)

### Emulator entities

The emulator config ([docker/config.json](docker/config.json)) pre-creates:

| Entity | Type | Notes |
|--------|------|-------|
| `test-queue` | Queue | Standard queue |
| `test-session-queue` | Queue | Session-aware (`RequiresSession: true`) |
| `test-topic` | Topic | With subscriptions `sub-1` and `sub-2` |

### Start the emulator

```sh
./scripts/emulator-start.sh
```

Starts the Service Bus emulator and SQL Edge containers, then polls `http://localhost:5300/health` until the emulator is ready (up to 120s).

### Stop the emulator

```sh
./scripts/emulator-stop.sh
```

Runs `docker compose down` to stop and remove both containers.

### Run the test suite

```sh
# Run all e2e suites
./tests/e2e/run-all.sh

# Run a single suite
./tests/e2e/test-queue.sh
```

The e2e tests live in `tests/e2e/` and are split by surface:

| File | Coverage |
|------|----------|
| `test-templates.sh` | `template list`, `template show` |
| `test-queue.sh` | Queue send, peek, receive, sessions |
| `test-topic.sh` | Topic send, peek, receive, list-subscriptions |
| `test-info.sh` | Queue/topic/subscription info, message count verification |
| `test-edge-cases.sh` | Empty queue timeout, `--body`/`--template` mutual exclusion |

`run-all.sh` builds the CLI, checks the emulator, then runs every `test-*.sh` suite in order.

### Emulator connection string

The emulator uses a static connection string with `UseDevelopmentEmulator=true`, which tells asb-cli to connect over plain AMQP (port 5672) instead of AMQPS:

```
Endpoint=sb://localhost;SharedAccessKeyName=RootManageSharedAccessKey;SharedAccessKey=SAS_KEY_VALUE;UseDevelopmentEmulator=true
```

The test config is at [tests/e2e/test-config.yaml](tests/e2e/test-config.yaml).

## License

MIT
