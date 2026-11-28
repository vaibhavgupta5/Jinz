//! Edesy Voice API (https://edesy.in/docs/voice-api). Places one-way calls: speak a text or play an MP3,
//! then the call ends. Results are read by asking for the call, so no public webhook is needed.

use serde_json::{json, Value};

const DEFAULT_BASE: &str = "https://voice-api.edesy.in";

pub struct Edesy {
    key: String,
    base: String,
    http: reqwest::Client,
}

pub enum Source<'a> {
    /// Spoken with Edesy's standard voice.
    Text { text: &'a str, language: &'a str },
    /// An https link to an MP3 or WAV file.
    Audio { url: &'a str },
}

#[derive(Debug, PartialEq, Eq)]
pub enum EdesyError {
    /// The wallet at Edesy is empty.
    NoBalance,
    /// The key was refused.
    BadKey,
    /// Too many calls at once. Try again soon.
    Busy,
    /// Edesy refused this call (bad number, number not ours...).
    Rejected(String),
    /// Edesy could not be reached or had an error. Try again.
    Down(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallInfo {
    /// queued | initiated | ringing | in-progress | completed | busy | no-answer | failed | canceled
    pub status: String,
    pub duration_secs: i32,
    pub hangup_cause: Option<String>,
    pub outcome: Option<String>,
}

impl CallInfo {
    pub fn is_final(&self) -> bool {
        matches!(
            self.status.as_str(),
            "completed" | "busy" | "no-answer" | "failed" | "canceled"
        )
    }
}

/// Our call status for an Edesy one.
pub fn our_status(edesy: &str) -> &'static str {
    match edesy {
        "in-progress" => "in_progress",
        "completed" => "completed",
        "busy" => "busy",
        "no-answer" => "no_answer",
        "failed" => "failed",
        "canceled" => "canceled",
        _ => "ringing",
    }
}

impl Edesy {
    pub fn new(key: String) -> Self {
        let base = std::env::var("EDESY_BASE_URL")
            .ok()
            .filter(|b| !b.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_BASE.to_string());
        Edesy {
            key,
            base: base.trim_end_matches('/').to_string(),
            http: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
        }
    }

    fn body(from: &str, to: &str, src: &Source<'_>, tag: &Value) -> Value {
        let mut b = json!({ "from": from, "to": to, "custom_parameters": tag, "timeout": 40 });
        match src {
            Source::Text { text, language } => {
                b["text"] = json!(text);
                b["language"] = json!(language);
            }
            Source::Audio { url } => b["audio_url"] = json!(url),
        }
        b
    }

    /// Start a call. Returns Edesy's call id.
    pub async fn place(
        &self,
        from: &str,
        to: &str,
        src: &Source<'_>,
        tag: Value,
    ) -> Result<String, EdesyError> {
        let res = self
            .http
            .post(format!("{}/v1/calls", self.base))
            .bearer_auth(&self.key)
            .json(&Self::body(from, to, src, &tag))
            .send()
            .await
            .map_err(|e| EdesyError::Down(e.to_string()))?;
        let code = res.status().as_u16();
        let v: Value = res.json().await.unwrap_or(Value::Null);
        match code {
            200..=299 => v["data"]["call_sid"]
                .as_str()
                .or_else(|| v["data"]["sid"].as_str())
                .map(String::from)
                .ok_or_else(|| EdesyError::Down("no call id in the answer".into())),
            401 | 403 => Err(EdesyError::BadKey),
            402 => Err(EdesyError::NoBalance),
            429 => Err(EdesyError::Busy),
            500..=599 => Err(EdesyError::Down(format!("Edesy error {code}"))),
            _ => Err(EdesyError::Rejected(error_text(&v, code))),
        }
    }

    pub async fn status(&self, sid: &str) -> Result<CallInfo, EdesyError> {
        let res = self
            .http
            .get(format!("{}/v1/calls/{}", self.base, sid))
            .bearer_auth(&self.key)
            .send()
            .await
            .map_err(|e| EdesyError::Down(e.to_string()))?;
        let code = res.status().as_u16();
        let v: Value = res.json().await.unwrap_or(Value::Null);
        match code {
            200..=299 => Ok(parse_info(&v["data"])),
            401 | 403 => Err(EdesyError::BadKey),
            429 => Err(EdesyError::Busy),
            _ => Err(EdesyError::Down(error_text(&v, code))),
        }
    }
}

fn error_text(v: &Value, code: u16) -> String {
    v["error"]["message"]
        .as_str()
        .or_else(|| v["message"].as_str())
        .or_else(|| v["error"].as_str())
        .map(String::from)
        .unwrap_or_else(|| format!("Edesy answered {code}"))
}

pub fn parse_info(d: &Value) -> CallInfo {
    CallInfo {
        status: d["status"].as_str().unwrap_or("queued").to_lowercase(),
        duration_secs: d["duration"]
            .as_i64()
            .or_else(|| d["duration"].as_str().and_then(|s| s.parse().ok()))
            .unwrap_or(0) as i32,
        hangup_cause: d["hangup_cause"].as_str().map(String::from),
        outcome: d["call_outcome"].as_str().map(String::from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_text_and_audio_bodies() {
        let t = Edesy::body(
            "+91801",
            "+91981",
            &Source::Text {
                text: "Hello",
                language: "hi-IN",
            },
            &json!({}),
        );
        assert_eq!(t["text"], "Hello");
        assert_eq!(t["language"], "hi-IN");
        assert!(t.get("audio_url").is_none());
        let a = Edesy::body(
            "+91801",
            "+91981",
            &Source::Audio {
                url: "https://x/y.mp3",
            },
            &json!({}),
        );
        assert_eq!(a["audio_url"], "https://x/y.mp3");
        assert!(a.get("text").is_none());
    }

    #[test]
    fn reads_call_status() {
        let i = parse_info(
            &json!({ "status": "completed", "duration": 42, "call_outcome": "answered" }),
        );
        assert!(i.is_final());
        assert_eq!(i.duration_secs, 42);
        assert_eq!(our_status("no-answer"), "no_answer");
        assert_eq!(our_status("initiated"), "ringing");
        assert!(!parse_info(&json!({ "status": "ringing" })).is_final());
    }
}
