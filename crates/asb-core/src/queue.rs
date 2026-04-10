use std::time::Duration;

use fe2o3_amqp::session::SessionHandle;
use fe2o3_amqp::types::primitives::Value;
use fe2o3_amqp::{Receiver, Sender};
use fe2o3_amqp_types::messaging::{Body, Data, Message};
use tokio::time::timeout;

use crate::address::queue_address;
use crate::error::AsbError;
use crate::message::format_message_output;

pub async fn send_to_queue(
    session: &mut SessionHandle<()>,
    queue: &str,
    message: Message<Data>,
) -> Result<(), AsbError> {
    let mut sender = Sender::attach(session, "asb-cli-sender", queue)
        .await
        .map_err(|e| AsbError::Send(e.to_string()))?;

    sender
        .send(message)
        .await
        .map_err(|e| AsbError::Send(e.to_string()))?;

    sender
        .close()
        .await
        .map_err(|e| AsbError::Send(e.to_string()))?;

    Ok(())
}

/// Short timeout for draining already-available messages from the broker.
const DRAIN_TIMEOUT: Duration = Duration::from_secs(1);

pub async fn receive_from_queue(
    session: &mut SessionHandle<()>,
    queue: &str,
    _session_id: Option<&str>,
    deadletter: bool,
    count: Option<u32>,
    mut on_message: impl FnMut(String),
) -> Result<(), AsbError> {
    let address = queue_address(queue, deadletter);

    let mut receiver = Receiver::attach(session, "asb-cli-receiver", &address)
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    let mut received = 0u32;

    loop {
        if let Some(max) = count {
            if received >= max {
                break;
            }
        }

        let delivery = match timeout(DRAIN_TIMEOUT, receiver.recv::<Body<Value>>()).await {
            Ok(Ok(delivery)) => delivery,
            Ok(Err(_)) | Err(_) => break,
        };

        let output = format_message_output(
            delivery.body(),
            &delivery.message().properties,
            received as usize,
        );

        receiver
            .accept(&delivery)
            .await
            .map_err(|e| AsbError::Receive(e.to_string()))?;

        on_message(output);
        received += 1;
    }

    receiver
        .close()
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    Ok(())
}

pub async fn peek_queue(
    session: &mut SessionHandle<()>,
    queue: &str,
    _session_id: Option<&str>,
    deadletter: bool,
    count: Option<u32>,
    mut on_message: impl FnMut(String),
) -> Result<(), AsbError> {
    let address = queue_address(queue, deadletter);
    let max = count.unwrap_or(1);

    let mut receiver = Receiver::attach(session, "asb-cli-peek", &address)
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    for i in 0..max {
        let delivery = match timeout(DRAIN_TIMEOUT, receiver.recv::<Body<Value>>()).await {
            Ok(Ok(delivery)) => delivery,
            Ok(Err(e)) => {
                eprintln!("peek error: {e}");
                break;
            }
            Err(_) => break,
        };

        let output =
            format_message_output(delivery.body(), &delivery.message().properties, i as usize);

        // Release instead of accept — non-destructive peek
        receiver
            .release(&delivery)
            .await
            .map_err(|e| AsbError::Receive(e.to_string()))?;

        on_message(output);
    }

    receiver
        .close()
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    Ok(())
}
