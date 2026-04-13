use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::Utc;
use fe2o3_amqp::connection::ConnectionHandle;
use fe2o3_amqp::sasl_profile::SaslProfile;
use fe2o3_amqp::session::SessionHandle;
use fe2o3_amqp::{Connection, Session};
use hmac::{Hmac, Mac};
use sha2::Sha256;

use crate::error::AsbError;

#[derive(Debug, Clone)]
pub struct ConnectionConfig {
    pub hostname: String,
    pub key_name: String,
    pub key_value: String,
    pub use_emulator: bool,
}

impl ConnectionConfig {
    pub fn endpoint_url(&self) -> String {
        format!("sb://{}/", self.hostname)
    }
}

pub fn parse_connection_string(conn_str: &str) -> Result<ConnectionConfig, AsbError> {
    let mut endpoint = None;
    let mut key_name = None;
    let mut key_value = None;
    let mut use_emulator = false;

    for part in conn_str.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((k, _)) = part.split_once('=') {
            match k.trim() {
                "Endpoint" => {
                    let idx = part.find('=').unwrap() + 1;
                    endpoint = Some(part[idx..].to_string());
                }
                "SharedAccessKeyName" => {
                    let idx = part.find('=').unwrap() + 1;
                    key_name = Some(part[idx..].to_string());
                }
                // SharedAccessKey value may contain '=' (base64 padding)
                "SharedAccessKey" => {
                    let idx = part.find('=').unwrap() + 1;
                    key_value = Some(part[idx..].to_string());
                }
                "UseDevelopmentEmulator" => {
                    let idx = part.find('=').unwrap() + 1;
                    use_emulator = part[idx..].trim().eq_ignore_ascii_case("true");
                }
                _ => {}
            }
        }
    }

    let endpoint = endpoint.ok_or_else(|| AsbError::Config("missing Endpoint".into()))?;
    let key_name =
        key_name.ok_or_else(|| AsbError::Config("missing SharedAccessKeyName".into()))?;
    let key_value = key_value.ok_or_else(|| AsbError::Config("missing SharedAccessKey".into()))?;

    // Extract hostname from endpoint like "sb://mynamespace.servicebus.windows.net/"
    let hostname = endpoint
        .trim_start_matches("sb://")
        .trim_start_matches("Sb://")
        .trim_end_matches('/')
        .to_string();

    if hostname.is_empty() {
        return Err(AsbError::Config("empty Endpoint hostname".into()));
    }

    Ok(ConnectionConfig {
        hostname,
        key_name,
        key_value,
        use_emulator,
    })
}

pub async fn connect(
    config: &ConnectionConfig,
) -> Result<(ConnectionHandle<()>, SessionHandle<()>), AsbError> {
    let mut connection = if config.use_emulator {
        let url = format!(
            "amqp://{}:{}@{}:5672",
            urlencoding::encode(&config.key_name),
            urlencoding::encode(&config.key_value),
            config.hostname
        );
        Connection::open("asb-cli", url.as_str())
            .await
            .map_err(|e| AsbError::Connection(e.to_string()))?
    } else {
        // Azure Service Bus uses alternative TLS establishment (AMQP spec §5.2.1):
        // TLS is negotiated before the AMQP handshake, not wrapped inside it.
        // Using Connection::open() with an amqps:// URL attempts the standard
        // TLS-inside-AMQP handshake which causes a "Connection reset by peer".
        let url = format!("amqps://{}:5671", config.hostname);
        Connection::builder()
            .container_id("asb-cli")
            .alt_tls_establishment(true)
            .sasl_profile(SaslProfile::Plain {
                username: config.key_name.clone(),
                password: config.key_value.clone(),
            })
            .open(url.as_str())
            .await
            .map_err(|e| AsbError::Connection(e.to_string()))?
    };

    let session = Session::begin(&mut connection)
        .await
        .map_err(|e| AsbError::Connection(e.to_string()))?;

    Ok((connection, session))
}

pub fn generate_sas_token(
    config: &ConnectionConfig,
    resource_uri: &str,
    expiry_secs: u64,
) -> String {
    let encoded_uri = urlencoding::encode(resource_uri);
    let expiry = Utc::now().timestamp() as u64 + expiry_secs;
    let to_sign = format!("{}\n{}", encoded_uri, expiry);

    type HmacSha256 = Hmac<Sha256>;
    let mut mac =
        HmacSha256::new_from_slice(config.key_value.as_bytes()).expect("HMAC key length is valid");
    mac.update(to_sign.as_bytes());
    let signature = BASE64.encode(mac.finalize().into_bytes());

    let encoded_signature = urlencoding::encode(&signature);
    format!(
        "SharedAccessSignature sr={}&sig={}&se={}&skn={}",
        encoded_uri, encoded_signature, expiry, config.key_name
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_connection_string() {
        let cs = "Endpoint=sb://myns.servicebus.windows.net/;SharedAccessKeyName=RootManage;SharedAccessKey=abc123==";
        let config = parse_connection_string(cs).unwrap();
        assert_eq!(config.hostname, "myns.servicebus.windows.net");
        assert_eq!(config.key_name, "RootManage");
        assert_eq!(config.key_value, "abc123==");
        assert!(!config.use_emulator);
    }

    #[test]
    fn parse_connection_string_missing_endpoint() {
        let cs = "SharedAccessKeyName=RootManage;SharedAccessKey=abc123";
        assert!(parse_connection_string(cs).is_err());
    }

    #[test]
    fn parse_emulator_connection_string() {
        let cs = "Endpoint=sb://localhost;SharedAccessKeyName=RootManageSharedAccessKey;SharedAccessKey=SAS_KEY_VALUE;UseDevelopmentEmulator=true";
        let config = parse_connection_string(cs).unwrap();
        assert_eq!(config.hostname, "localhost");
        assert!(config.use_emulator);
    }

    #[test]
    fn generate_sas_token_is_non_empty() {
        let config = ConnectionConfig {
            hostname: "myns.servicebus.windows.net".into(),
            key_name: "RootManage".into(),
            key_value: "abc123==".into(),
            use_emulator: false,
        };
        let token =
            generate_sas_token(&config, "https://myns.servicebus.windows.net/myqueue", 3600);
        assert!(token.starts_with("SharedAccessSignature sr="));
        assert!(token.contains("&skn=RootManage"));
    }
}
