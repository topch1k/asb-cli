use quick_xml::events::Event;
use quick_xml::Reader;

use crate::connection::ConnectionConfig;
use crate::error::AsbError;

#[derive(Debug, Default, serde::Serialize)]
pub struct EntityInfo {
    pub name: String,
    pub active_message_count: i64,
    pub dead_letter_message_count: i64,
    pub scheduled_message_count: i64,
    pub transfer_message_count: i64,
    pub transfer_dead_letter_message_count: i64,
    pub size_in_bytes: i64,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub accessed_at: String,
}

pub async fn get_queue_info(
    config: &ConnectionConfig,
    queue: &str,
) -> Result<EntityInfo, AsbError> {
    let xml = fetch_entity_xml(config, queue).await?;
    parse_entity_info(&xml, queue)
}

pub async fn get_topic_info(
    config: &ConnectionConfig,
    topic: &str,
) -> Result<EntityInfo, AsbError> {
    let xml = fetch_entity_xml(config, topic).await?;
    parse_entity_info(&xml, topic)
}

pub async fn get_subscription_info(
    config: &ConnectionConfig,
    topic: &str,
    subscription: &str,
) -> Result<EntityInfo, AsbError> {
    let path = format!("{}/subscriptions/{}", topic, subscription);
    let xml = fetch_entity_xml(config, &path).await?;
    parse_entity_info(&xml, subscription)
}

async fn fetch_entity_xml(
    config: &ConnectionConfig,
    entity_path: &str,
) -> Result<String, AsbError> {
    let (scheme, port_suffix) = if config.use_emulator {
        ("http", ":5300")
    } else {
        ("https", "")
    };

    let resource_uri = format!("https://{}/{}", config.hostname, entity_path);
    let sas_token = crate::connection::generate_sas_token(config, &resource_uri, 300);

    let url = format!(
        "{}://{}{}/{}?api-version=2017-04",
        scheme, config.hostname, port_suffix, entity_path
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

    response
        .text()
        .await
        .map_err(|e| AsbError::Management(e.to_string()))
}

fn parse_entity_info(xml: &str, name: &str) -> Result<EntityInfo, AsbError> {
    let mut reader = Reader::from_str(xml);
    let mut info = EntityInfo {
        name: name.to_string(),
        ..Default::default()
    };

    let mut current_element = String::new();
    let mut in_count_details = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                let tag = String::from_utf8_lossy(local.as_ref()).to_string();
                if tag == "CountDetails" {
                    in_count_details = true;
                }
                current_element = tag;
            }
            Ok(Event::Text(ref e)) => {
                let text = e
                    .unescape()
                    .map_err(|e| AsbError::Management(format!("XML parse error: {e}")))?
                    .to_string();
                let text = text.trim().to_string();
                if text.is_empty() {
                    continue;
                }

                if in_count_details {
                    match current_element.as_str() {
                        "ActiveMessageCount" => {
                            info.active_message_count = text.parse().unwrap_or(0);
                        }
                        "DeadLetterMessageCount" => {
                            info.dead_letter_message_count = text.parse().unwrap_or(0);
                        }
                        "ScheduledMessageCount" => {
                            info.scheduled_message_count = text.parse().unwrap_or(0);
                        }
                        "TransferMessageCount" => {
                            info.transfer_message_count = text.parse().unwrap_or(0);
                        }
                        "TransferDeadLetterMessageCount" => {
                            info.transfer_dead_letter_message_count = text.parse().unwrap_or(0);
                        }
                        _ => {}
                    }
                } else {
                    match current_element.as_str() {
                        "SizeInBytes" => {
                            info.size_in_bytes = text.parse().unwrap_or(0);
                        }
                        "Status" => {
                            info.status = text;
                        }
                        "CreatedAt" => {
                            info.created_at = text;
                        }
                        "UpdatedAt" => {
                            info.updated_at = text;
                        }
                        "AccessedAt" => {
                            info.accessed_at = text;
                        }
                        _ => {}
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                if local.as_ref() == b"CountDetails" {
                    in_count_details = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(AsbError::Management(format!("XML parse error: {e}"))),
            _ => {}
        }
    }

    Ok(info)
}

pub fn format_entity_info(info: &EntityInfo) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Entity:       {}", info.name));
    lines.push(format!("Status:       {}", info.status));
    lines.push(format!("Size (bytes): {}", info.size_in_bytes));
    lines.push(String::new());
    lines.push("Message counts:".to_string());
    lines.push(format!(
        "  Active:                {}",
        info.active_message_count
    ));
    lines.push(format!(
        "  Dead letter:           {}",
        info.dead_letter_message_count
    ));
    lines.push(format!(
        "  Scheduled:             {}",
        info.scheduled_message_count
    ));
    lines.push(format!(
        "  Transfer:              {}",
        info.transfer_message_count
    ));
    lines.push(format!(
        "  Transfer dead letter:  {}",
        info.transfer_dead_letter_message_count
    ));
    lines.push(String::new());
    lines.push(format!("Created at:   {}", info.created_at));
    lines.push(format!("Updated at:   {}", info.updated_at));
    lines.push(format!("Accessed at:  {}", info.accessed_at));
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_queue_xml() -> &'static str {
        r#"<?xml version="1.0" encoding="utf-8"?>
<entry xmlns="http://www.w3.org/2005/Atom">
  <title type="text">test-queue</title>
  <content type="application/xml">
    <QueueDescription xmlns="http://schemas.microsoft.com/netservices/2010/10/servicebus/connect">
      <SizeInBytes>1024</SizeInBytes>
      <Status>Active</Status>
      <CreatedAt>2024-01-15T10:30:00Z</CreatedAt>
      <UpdatedAt>2024-01-16T08:00:00Z</UpdatedAt>
      <AccessedAt>2024-01-16T12:00:00Z</AccessedAt>
      <CountDetails xmlns:d3p1="http://schemas.microsoft.com/netservices/2011/06/servicebus">
        <d3p1:ActiveMessageCount>42</d3p1:ActiveMessageCount>
        <d3p1:DeadLetterMessageCount>3</d3p1:DeadLetterMessageCount>
        <d3p1:ScheduledMessageCount>1</d3p1:ScheduledMessageCount>
        <d3p1:TransferMessageCount>0</d3p1:TransferMessageCount>
        <d3p1:TransferDeadLetterMessageCount>0</d3p1:TransferDeadLetterMessageCount>
      </CountDetails>
    </QueueDescription>
  </content>
</entry>"#
    }

    #[test]
    fn parse_queue_info_from_xml() {
        let info = parse_entity_info(sample_queue_xml(), "test-queue").unwrap();
        assert_eq!(info.name, "test-queue");
        assert_eq!(info.active_message_count, 42);
        assert_eq!(info.dead_letter_message_count, 3);
        assert_eq!(info.scheduled_message_count, 1);
        assert_eq!(info.transfer_message_count, 0);
        assert_eq!(info.size_in_bytes, 1024);
        assert_eq!(info.status, "Active");
    }

    #[test]
    fn parse_empty_count_details() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<entry xmlns="http://www.w3.org/2005/Atom">
  <title type="text">empty-queue</title>
  <content type="application/xml">
    <QueueDescription xmlns="http://schemas.microsoft.com/netservices/2010/10/servicebus/connect">
      <Status>Active</Status>
      <CountDetails xmlns:d3p1="http://schemas.microsoft.com/netservices/2011/06/servicebus">
        <d3p1:ActiveMessageCount>0</d3p1:ActiveMessageCount>
        <d3p1:DeadLetterMessageCount>0</d3p1:DeadLetterMessageCount>
        <d3p1:ScheduledMessageCount>0</d3p1:ScheduledMessageCount>
        <d3p1:TransferMessageCount>0</d3p1:TransferMessageCount>
        <d3p1:TransferDeadLetterMessageCount>0</d3p1:TransferDeadLetterMessageCount>
      </CountDetails>
    </QueueDescription>
  </content>
</entry>"#;
        let info = parse_entity_info(xml, "empty-queue").unwrap();
        assert_eq!(info.active_message_count, 0);
        assert_eq!(info.dead_letter_message_count, 0);
        assert_eq!(info.status, "Active");
    }

    #[test]
    fn format_entity_info_output() {
        let info = EntityInfo {
            name: "test-queue".to_string(),
            active_message_count: 10,
            dead_letter_message_count: 2,
            scheduled_message_count: 0,
            transfer_message_count: 0,
            transfer_dead_letter_message_count: 0,
            size_in_bytes: 512,
            status: "Active".to_string(),
            created_at: "2024-01-15T10:30:00Z".to_string(),
            updated_at: "2024-01-16T08:00:00Z".to_string(),
            accessed_at: "2024-01-16T12:00:00Z".to_string(),
        };
        let output = format_entity_info(&info);
        assert!(output.contains("Entity:       test-queue"));
        assert!(output.contains("Active:                10"));
        assert!(output.contains("Dead letter:           2"));
    }
}
