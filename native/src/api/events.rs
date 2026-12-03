//! Channels DVR's live change feed, `GET /dvr/events/subscribe` — a
//! long-lived chunked response with one JSON object per line, the same
//! feed the DVR's own web admin page uses to keep its views current
//! (confirmed by reading its `bundle.js`). Each line carries `Type`,
//! `Name`, and sometimes `Value`:
//!
//! - `hello` — first line of every connection; the admin page treats it
//!   as "reload everything" (covers whatever changed while disconnected).
//! - `jobs.created` / `jobs.updated` / `jobs.deleted` — `Name` is the job id.
//! - `programs.set` — `Name` is a program id, `Value` its new
//!   `/dvr/programs` status string (empty when cleared).
//! - `files.created` / `files.updated` / `files.deleted` — `Name` is the
//!   recording file id.
//! - `rules.created` / `rules.updated` / `rules.deleted` — passes.
//! - `activities.set` — tuner/recording progress chatter, ignored here.
//!
//! Guide listings themselves have no event; see `fetch_guide_updated_at`.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DvrEvent {
    pub kind: String,
    pub name: String,
    pub value: Option<String>,
}

pub fn parse_line(line: &str) -> Option<DvrEvent> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    let kind = v.get("Type")?.as_str()?.to_string();
    let name = v
        .get("Name")
        .and_then(|n| n.as_str())
        .unwrap_or_default()
        .to_string();
    let value = v.get("Value").and_then(|n| n.as_str()).map(str::to_string);
    Some(DvrEvent { kind, name, value })
}

/// Connects and calls `on_event` for each event until the connection ends.
/// Returns `Ok` when the server closed it cleanly, `Err` on a failure; the
/// caller reconnects either way.
pub async fn stream(server_url: &str, mut on_event: impl FnMut(DvrEvent)) -> Result<(), String> {
    let base = server_url.trim_end_matches('/');
    // No overall timeout (the response never "finishes"); TCP keepalive
    // instead, so a DVR that vanishes without closing the socket (power
    // loss, network drop) is noticed rather than waited on forever — the
    // feed itself can legitimately go quiet for hours.
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .tcp_keepalive(Duration::from_secs(30))
        .build()
        .map_err(|e| format!("event client: {e}"))?;
    let mut resp = client
        .get(format!("{base}/dvr/events/subscribe"))
        .send()
        .await
        .map_err(|e| format!("Network error reaching {base}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "API error {}: GET /dvr/events/subscribe",
            resp.status()
        ));
    }

    let mut buf: Vec<u8> = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| format!("event stream from {base}: {e}"))?
    {
        buf.extend_from_slice(&chunk);
        while let Some(nl) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=nl).collect();
            if let Some(event) = parse_line(&String::from_utf8_lossy(&line)) {
                on_event(event);
            }
        }
    }
    Ok(())
}

/// `GET /dvr` → `guide.updated_at`: when the DVR last pulled new guide
/// listings (roughly daily). Unix seconds.
pub async fn fetch_guide_updated_at(server_url: &str) -> Result<i64, String> {
    let base = server_url.trim_end_matches('/');
    let resp = reqwest::get(format!("{base}/dvr"))
        .await
        .map_err(|e| format!("Network error reaching {base}: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("API error {}: GET /dvr", resp.status()));
    }
    let v: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse /dvr response: {e}"))?;
    v.pointer("/guide/updated_at")
        .and_then(|t| t.as_i64())
        .ok_or_else(|| "/dvr response has no guide.updated_at".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_event_lines() {
        assert_eq!(
            parse_line(r#"{"Type":"hello", "Version":"2026.10.24.0621"}"#),
            Some(DvrEvent {
                kind: "hello".into(),
                name: String::new(),
                value: None
            })
        );
        assert_eq!(
            parse_line(
                r#"{"Type":"programs.set","Name":"EP024874280034","Value":"recording-1794132000-1"}"#
            ),
            Some(DvrEvent {
                kind: "programs.set".into(),
                name: "EP024874280034".into(),
                value: Some("recording-1794132000-1".into())
            })
        );
        assert_eq!(
            parse_line(r#"{"Type":"files.updated","Name":"101673","UpdatedAt":1796313104752}"#)
                .map(|e| (e.kind, e.name)),
            Some(("files.updated".into(), "101673".into()))
        );
        assert_eq!(parse_line(""), None);
        assert_eq!(parse_line("not json"), None);
    }
}

#[cfg(test)]
mod live_tests {
    /// Needs a reachable Channels DVR: `DVR_URL=http://host:8089 cargo test -- --ignored events`.
    #[tokio::test]
    #[ignore = "needs DVR_URL"]
    async fn events_stream_says_hello_and_guide_timestamp_parses() {
        let url = std::env::var("DVR_URL").expect("set DVR_URL");
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let task = {
            let url = url.clone();
            tokio::spawn(async move { super::stream(&url, |e| drop(tx.send(e))).await })
        };
        let first = tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
            .await
            .expect("no event within 5s")
            .expect("stream ended");
        assert_eq!(first.kind, "hello");
        task.abort();
        assert!(super::fetch_guide_updated_at(&url).await.unwrap() > 1_600_000_000);
    }
}
