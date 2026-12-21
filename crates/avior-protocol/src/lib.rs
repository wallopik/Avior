#![forbid(unsafe_code)]

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{io::Read, time::Duration};
use url::Url;

pub mod discovery;
pub mod processes;
pub mod scan;

#[derive(Deserialize)]
struct Envelope {
    url: String,
    token: String,
}

#[derive(Clone)]
pub struct Invitation {
    url: Url,
    token: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Session {
    pub session_id: String,
    pub server_name: String,
    pub minecraft_nick: String,
    pub expires_at: f64,
    pub token: String,
}

impl Invitation {
    pub fn parse(key: &str) -> Result<Self, &'static str> {
        let invalid = "Некорректный ключ приглашения";
        if key.len() > 2048 {
            return Err(invalid);
        }
        let raw = URL_SAFE_NO_PAD
            .decode(key.strip_prefix("AV1.").ok_or(invalid)?)
            .map_err(|_| invalid)?;
        let envelope: Envelope = serde_json::from_slice(&raw).map_err(|_| invalid)?;
        if !(40..=64).contains(&envelope.token.len())
            || !envelope
                .token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(invalid);
        }
        let url = Url::parse(&envelope.url).map_err(|_| invalid)?;
        let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
        if !(url.scheme() == "https" || url.scheme() == "http" && local)
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return Err(invalid);
        }
        Ok(Self {
            url,
            token: envelope.token,
        })
    }

    pub fn connect(&self) -> Result<Session, String> {
        let value = self.post("session", &self.token, &serde_json::json!({}))?;
        serde_json::from_value(value).map_err(|_| "Некорректный ответ сервера".into())
    }

    pub fn upload(&self, session: &Session, report: &Value) -> Result<Value, String> {
        self.post("reports", &session.token, report)
    }

    fn post(&self, path: &str, token: &str, body: &Value) -> Result<Value, String> {
        let base = self.url.as_str().trim_end_matches('/');
        let endpoint = format!("{base}/{path}");
        let client = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(30))
            .user_agent(concat!("Avior/", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|_| "Ошибка HTTP-клиента")?;
        let response = client
            .post(endpoint)
            .bearer_auth(token)
            .json(body)
            .send()
            .map_err(|_| "Не удалось связаться с сервером")?;
        if !response.status().is_success() {
            return Err(format!("Сервер отклонил запрос: {}", response.status()));
        }
        let mut data = Vec::new();
        response
            .take(4 * 1024 * 1024 + 1)
            .read_to_end(&mut data)
            .map_err(|_| "Ошибка чтения ответа")?;
        if data.len() > 4 * 1024 * 1024 {
            return Err("Слишком большой ответ сервера".into());
        }
        serde_json::from_slice(&data).map_err(|_| "Некорректный ответ сервера".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(url: &str, token: &str) -> String {
        format!(
            "AV1.{}",
            URL_SAFE_NO_PAD.encode(serde_json::json!({"url": url, "token": token}).to_string())
        )
    }

    #[test]
    fn validates_invitation_address_and_token() {
        let token = "a".repeat(43);
        assert!(Invitation::parse(&key("https://example.org", &token)).is_ok());
        assert!(Invitation::parse(&key("http://localhost:8765", &token)).is_ok());
        assert!(Invitation::parse(&key("http://example.org", &token)).is_err());
        assert!(Invitation::parse(&key("https://user@example.org", &token)).is_err());
        assert!(Invitation::parse(&key("https://example.org?x=1", &token)).is_err());
        assert!(Invitation::parse(&key("https://example.org", "short")).is_err());
    }

    #[test]
    fn connects_with_bearer_token_to_local_server() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            thread,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let token = "a".repeat(43);
        let expected = token.clone();
        let server = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut buffer = [0; 4096];
            let count = socket.read(&mut buffer).unwrap();
            let request = String::from_utf8_lossy(&buffer[..count]).to_ascii_lowercase();
            assert!(request.starts_with("post /session "));
            assert!(request.contains(&format!("authorization: bearer {expected}")));
            let body = r#"{"session_id":"1","server_name":"server","minecraft_nick":"Steve","expires_at":1,"token":"session"}"#;
            write!(socket, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body).unwrap();
        });
        let invitation = Invitation::parse(&key(&format!("http://{address}"), &token)).unwrap();
        let session = invitation.connect().unwrap();
        assert_eq!(session.minecraft_nick, "Steve");
        server.join().unwrap();
    }
}
