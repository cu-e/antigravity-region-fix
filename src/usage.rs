//! A small, read-only view over the official "agy usage --json" command.
//! Never forward the CLI response verbatim: it includes unrelated metadata.
use crate::session;
use anyhow::{ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    net::Ipv4Addr,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    runtime::Builder,
    sync::{Mutex, Semaphore},
    time::timeout,
};

#[derive(Serialize, Debug)]
pub struct Usage {
    pub version: u8,
    pub updated_at: u64,
    pub groups: Vec<Group>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Group {
    pub name: String,
    pub buckets: Vec<Bucket>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct Bucket {
    pub window: String,
    #[serde(rename(deserialize = "remaining_fraction"), default)]
    pub remaining_percent: Option<f64>,
    pub reset_time: Option<String>,
}

fn parse(data: &[u8]) -> Result<Usage> {
    let json: serde_json::Value =
        serde_json::from_slice(data).context("agy вернул некорректный JSON")?;
    ensure!(
        json.get("status").is_none_or(|v| v == "SUCCESS"),
        "agy не вернул успешный статус"
    );
    let raw = json
        .pointer("/command/data/groups")
        .context("В ответе agy нет лимитов")?;
    let mut groups: Vec<Group> = serde_json::from_value(raw.clone())
        .map_err(|_| anyhow::anyhow!("Неизвестный формат лимитов agy"))?;
    ensure!(
        groups.iter().any(|g| !g.buckets.is_empty()),
        "Для этого аккаунта нет данных о лимитах"
    );
    for group in &mut groups {
        ensure!(
            group.name.len() <= 160
                && !group.name.contains(['@', ':'])
                && !group.name.chars().any(char::is_control),
            "Некорректная группа"
        );
        for bucket in &mut group.buckets {
            ensure!(
                bucket.window.len() <= 32
                    && bucket
                        .window
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || c == b'_'),
                "Некорректный период"
            );
            if let Some(reset) = &bucket.reset_time {
                ensure!(
                    reset.len() <= 40
                        && reset
                            .bytes()
                            .all(|c| c.is_ascii_digit() || b"-:+TZ.".contains(&c)),
                    "Некорректное время сброса"
                );
            }
            if let Some(value) = &mut bucket.remaining_percent {
                ensure!((0.0..=1.0).contains(value), "Некорректная доля лимита");
                *value = (*value * 10000.0).round() / 100.0;
            }
        }
    }
    Ok(Usage {
        version: 1,
        updated_at: SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs(),
        groups,
    })
}

pub async fn fetch() -> Result<Usage> {
    let out = session::query(&["usage", "--json"]).await?;
    ensure!(
        out.status.success(),
        "Лимиты недоступны. Проверьте agy login --status и agy usage --json"
    );
    parse(&out.stdout)
}

pub fn snapshot() -> Result<Usage> {
    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(fetch())
}

// One server, one in-memory snapshot. Coalesce concurrent widget refreshes.
// Error responses have a shorter lifetime, and never contain account data.
struct Cached {
    expires: Instant,
    session: Option<SystemTime>,
    status: &'static str,
    json: String,
}

type Cache = Arc<Mutex<Option<Cached>>>;

async fn response(socket: &mut TcpStream, status: &str, body: &str) -> Result<()> {
    let msg = format!("HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n{body}",body.len());
    socket.write_all(msg.as_bytes()).await?;
    Ok(())
}

async fn handle(mut socket: TcpStream, cache: Cache) -> Result<()> {
    let mut buf = [0; 4096];
    let mut len = 0;
    while !buf[..len].windows(4).any(|s| s == b"\r\n\r\n") {
        let n = socket.read(&mut buf[len..]).await?;
        if n == 0 {
            return Ok(());
        }
        len += n;
    }
    let request = std::str::from_utf8(&buf[..len])?;
    let mut lines = request.split("\r\n");
    if !matches!(
        lines.next(),
        Some("GET /v1/usage HTTP/1.1" | "GET /v1/usage HTTP/1.0")
    ) {
        return response(&mut socket, "404 Not Found", r#"{"error":"not_found"}"#).await;
    }
    // A native widget can talk to loopback. Reject browser cross-origin
    // requests and foreign Host headers before starting a CLI process.
    let mut host = None;
    for line in lines.take_while(|s| !s.is_empty()) {
        let (key, value) = line.split_once(':').context("invalid header")?;
        if key.eq_ignore_ascii_case("host") {
            ensure!(host.is_none(), "duplicate host");
            host = Some(value.trim());
        }
        if key.eq_ignore_ascii_case("origin")
            || (key.eq_ignore_ascii_case("sec-fetch-site")
                && !matches!(value.trim(), "same-origin" | "none"))
        {
            return response(&mut socket, "403 Forbidden", r#"{"error":"forbidden"}"#).await;
        }
    }
    let addr = socket.local_addr()?;
    if !host.is_some_and(|h| h == addr.to_string() || h == format!("localhost:{}", addr.port())) {
        return response(&mut socket, "403 Forbidden", r#"{"error":"forbidden"}"#).await;
    }
    let (status, json) = {
        let mut entry = cache.lock().await;
        let revision = session::revision();
        if entry
            .as_ref()
            .is_none_or(|v| Instant::now() >= v.expires || v.session != revision)
        {
            let (seconds, status, json) = match fetch().await {
                Ok(data) => (60, "200 OK", serde_json::to_string(&data)?),
                Err(_) => (
                    10,
                    "503 Service Unavailable",
                    r#"{"error":"usage_unavailable"}"#.into(),
                ),
            };
            if revision != session::revision() {
                drop(entry);
                return response(
                    &mut socket,
                    "503 Service Unavailable",
                    r#"{"error":"session_changed"}"#,
                )
                .await;
            }
            *entry = Some(Cached {
                expires: Instant::now() + Duration::from_secs(seconds),
                session: revision,
                status,
                json,
            });
        }
        let cached = entry.as_ref().unwrap();
        (cached.status, cached.json.clone())
    };
    response(&mut socket, status, &json).await
}

pub fn serve(port: u16) -> Result<()> {
    Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).await?;
            println!("http://{}/v1/usage", listener.local_addr()?);
            let cache = Arc::new(Mutex::new(None));
            let slots = Arc::new(Semaphore::new(16));
            loop {
                let permit = slots.clone().acquire_owned().await?;
                let (socket, _) = listener.accept().await?;
                let cache = cache.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let _ = timeout(Duration::from_secs(25), handle(socket, cache)).await;
                });
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn usage(fraction: serde_json::Value) -> Result<Usage> {
        let doc = json!({"command":{"data":{"groups":[{
            "name":"Test group","buckets":[{"window":"5h","remaining_fraction":fraction},
                {"window":"weekly"}]
        }]}}});
        parse(&serde_json::to_vec(&doc)?)
    }

    #[test]
    fn missing_quota_is_unknown_and_zero_is_empty() {
        let report = usage(json!(0)).unwrap();
        let data = &report.groups[0].buckets;
        assert_eq!(data[0].remaining_percent, Some(0.));
        assert_eq!(data[1].remaining_percent, None);
        assert!(data[1].reset_time.is_none());
        assert_eq!(
            usage(json!(0.45678)).unwrap().groups[0].buckets[0].remaining_percent,
            Some(45.68)
        );
    }

    #[test]
    fn malformed_or_failed_usage_is_not_a_valid_report() {
        assert!(usage(json!(-0.2)).is_err());
        assert!(usage(json!(123)).is_err());
        assert!(usage(json!("private@example.org")).is_err());
        assert!(parse(br#"{"command":{"data":{"groups":[]}}}"#).is_err());
        assert!(parse(br#"{"status":"ERROR","response":"private"}"#).is_err());
    }
}
