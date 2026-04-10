use std::time::Duration;

use fe2o3_amqp::session::SessionHandle;
use fe2o3_amqp::types::primitives::Value;
use fe2o3_amqp::{Receiver, Sender};
use fe2o3_amqp_types::messaging::{Body, Data, Message};
use quick_xml::events::Event;
use quick_xml::Reader;
use tokio::time::timeout;

use crate::address::subscription_address;
use crate::connection::ConnectionConfig;
use crate::error::AsbError;
use crate::message::format_message_output;

pub async fn send_to_topic(
    session: &mut SessionHandle<()>,
    topic: &str,
    message: Message<Data>,
) -> Result<(), AsbError> {
    let mut sender = Sender::attach(session, "asb-cli-topic-sender", topic)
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

pub async fn receive_from_subscription(
    session: &mut SessionHandle<()>,
    topic: &str,
    subscription: &str,
    deadletter: bool,
    count: Option<u32>,
    listen: bool,
    recv_timeout: Duration,
) -> Result<Vec<String>, AsbError> {
    let address = subscription_address(topic, subscription, deadletter);

    let mut receiver = Receiver::attach(session, "asb-cli-sub-receiver", &address)
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    let mut messages = Vec::new();
    let mut received = 0u32;

    loop {
        if let Some(max) = count {
            if received >= max {
                break;
            }
        }

        let delivery = match timeout(recv_timeout, receiver.recv::<Body<Value>>()).await {
            Ok(Ok(delivery)) => delivery,
            Ok(Err(e)) => {
                if listen {
                    eprintln!("receive error: {e}, retrying...");
                    continue;
                }
                break;
            }
            Err(_) => {
                if listen && count.is_none() {
                    continue;
                }
                break;
            }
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

        println!("{output}");
        messages.push(output);
        received += 1;
    }

    receiver
        .close()
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    Ok(messages)
}

pub async fn peek_subscription(
    session: &mut SessionHandle<()>,
    topic: &str,
    subscription: &str,
    deadletter: bool,
    count: Option<u32>,
    recv_timeout: Duration,
) -> Result<Vec<String>, AsbError> {
    let address = subscription_address(topic, subscription, deadletter);
    let max = count.unwrap_or(1);

    let mut receiver = Receiver::attach(session, "asb-cli-sub-peek", &address)
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    let mut messages = Vec::new();

    for i in 0..max {
        let delivery = match timeout(recv_timeout, receiver.recv::<Body<Value>>()).await {
            Ok(Ok(delivery)) => delivery,
            Ok(Err(e)) => {
                eprintln!("peek error: {e}");
                break;
            }
            Err(_) => break,
        };

        let output = format_message_output(
            delivery.body(),
            &delivery.message().properties,
            i as usize,
        );

        // Release instead of accept — non-destructive peek
        receiver
            .release(&delivery)
            .await
            .map_err(|e| AsbError::Receive(e.to_string()))?;

        println!("{output}");
        messages.push(output);
    }

    receiver
        .close()
        .await
        .map_err(|e| AsbError::Receive(e.to_string()))?;

    Ok(messages)
}

pub async fn list_subscriptions(
    config: &ConnectionConfig,
    topic: &str,
) -> Result<Vec<String>, AsbError> {
    let (scheme, port_suffix) = if config.use_emulator {
        ("http", ":5300")
    } else {
        ("https", "")
    };

    let resource_uri = format!("https://{}/{}", config.hostname, topic);
    let sas_token = crate::connection::generate_sas_token(config, &resource_uri, 300);

    let url = format!(
        "{}://{}{}/{}/subscriptions?api-version=2017-04",
        scheme, config.hostname, port_suffix, topic
    );

    let client = reqwest::Client::new();
    let response = client
        .get(&url)
        .header("Authorization", &sas_token)
        .send()
        .await?;

    if !response.status().is_success() {
        return Err(AsbError::Management(format!(
            "HTTP {}: {}",
            response.status(),
            response.text().await.unwrap_or_default()
        )));
    }

    let xml_body = response.text().await?;
    parse_subscription_names(&xml_body)
}

fn parse_subscription_names(xml: &str) -> Result<Vec<String>, AsbError> {
    let mut reader = Reader::from_str(xml);
    let mut names = Vec::new();
    let mut in_title = false;
    let mut depth = 0;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                if local.as_ref() == b"entry" {
                    depth += 1;
                }
                if depth > 0 && local.as_ref() == b"title" {
                    in_title = true;
                }
            }
            Ok(Event::Text(ref e)) if in_title => {
                let name = e
                    .unescape()
                    .map_err(|e| AsbError::Management(format!("XML parse error: {e}")))?
                    .to_string();
                if !name.trim().is_empty() {
                    names.push(name.trim().to_string());
                }
                in_title = false;
            }
            Ok(Event::End(ref e)) => {
                if e.local_name().as_ref() == b"entry" {
                    depth -= 1;
                }
                if e.local_name().as_ref() == b"title" {
                    in_title = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AsbError::Management(format!("XML parse error: {e}"))),
            _ => {}
        }
    }

    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_subscription_names_from_atom_xml() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title type="text">Subscriptions</title>
  <entry>
    <title type="text">sub-one</title>
    <content type="application/xml"></content>
  </entry>
  <entry>
    <title type="text">sub-two</title>
    <content type="application/xml"></content>
  </entry>
</feed>"#;
        let names = parse_subscription_names(xml).unwrap();
        assert_eq!(names, vec!["sub-one", "sub-two"]);
    }

    #[test]
    fn parse_empty_feed() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title type="text">Subscriptions</title>
</feed>"#;
        let names = parse_subscription_names(xml).unwrap();
        assert!(names.is_empty());
    }
}
