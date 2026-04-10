use fe2o3_amqp_types::messaging::{Body, Data, Message, Properties};
use fe2o3_amqp_types::primitives::{Binary, Value};

use crate::error::AsbError;

pub fn build_message(body: &str, session_id: Option<&str>) -> Result<Message<Data>, AsbError> {
    // Validate that body is valid JSON
    let json_value: serde_json::Value = serde_json::from_str(body)?;
    let body_bytes = serde_json::to_vec(&json_value)?;

    let mut message = Message::builder().data(Binary::from(body_bytes)).build();

    if let Some(sid) = session_id {
        message.properties = Some(Properties::builder().group_id(sid.to_string()).build());
    }

    Ok(message)
}

pub fn format_delivery_body(body: &Body<Value>) -> String {
    match body {
        Body::Data(batch) => {
            let bytes: Vec<u8> = batch.iter().flat_map(|d| d.0.iter().copied()).collect();
            match serde_json::from_slice::<serde_json::Value>(&bytes) {
                Ok(val) => serde_json::to_string_pretty(&val)
                    .unwrap_or_else(|_| String::from_utf8_lossy(&bytes).to_string()),
                Err(_) => String::from_utf8_lossy(&bytes).to_string(),
            }
        }
        Body::Value(val) => format!("{:?}", val.0),
        Body::Sequence(seq) => format!("{seq:?}"),
        Body::Empty => "(empty)".to_string(),
    }
}

pub fn format_message_output(
    body: &Body<Value>,
    properties: &Option<Properties>,
    index: usize,
) -> String {
    let mut output = serde_json::Map::new();

    output.insert(
        "index".to_string(),
        serde_json::Value::Number(index.into()),
    );

    if let Some(props) = properties {
        let mut props_map = serde_json::Map::new();
        if let Some(ref id) = props.message_id {
            props_map.insert(
                "message_id".to_string(),
                serde_json::Value::String(format!("{id:?}")),
            );
        }
        if let Some(ref gid) = props.group_id {
            props_map.insert(
                "session_id".to_string(),
                serde_json::Value::String(gid.clone()),
            );
        }
        if let Some(ref cid) = props.correlation_id {
            props_map.insert(
                "correlation_id".to_string(),
                serde_json::Value::String(format!("{cid:?}")),
            );
        }
        if let Some(ref ct) = props.content_type {
            props_map.insert(
                "content_type".to_string(),
                serde_json::Value::String(ct.to_string()),
            );
        }
        if let Some(ref subj) = props.subject {
            props_map.insert(
                "subject".to_string(),
                serde_json::Value::String(subj.clone()),
            );
        }
        if !props_map.is_empty() {
            output.insert(
                "properties".to_string(),
                serde_json::Value::Object(props_map),
            );
        }
    }

    let body_str = format_delivery_body(body);
    if let Ok(body_val) = serde_json::from_str::<serde_json::Value>(&body_str) {
        output.insert("body".to_string(), body_val);
    } else {
        output.insert("body".to_string(), serde_json::Value::String(body_str));
    }

    serde_json::to_string_pretty(&serde_json::Value::Object(output)).unwrap_or_default()
}
