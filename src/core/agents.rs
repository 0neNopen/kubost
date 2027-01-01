//! Bounded untrusted input shared by command line, IPC and local drops.
use serde::{Deserialize, Serialize};

pub const LIMIT: usize = 4096;
pub const TTL: u64 = 1800;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Working,
    Waiting,
    Done,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Tone {
    #[default]
    Info,
    Success,
    Warn,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub name: String,
    pub state: Stage,
    #[serde(default)]
    pub summary: String,
    pub step: Option<u16>,
    pub total: Option<u16>,
    pub updated_at: Option<u64>,
}
impl Status {
    pub fn label(&self) -> String {
        let stage = match self.state {
            Stage::Working => "Working",
            Stage::Waiting => "Needs input",
            Stage::Done => "Done",
            Stage::Error => "Error",
        };
        match (self.step, self.total) {
            (Some(a), Some(b)) => format!("{stage} {a}/{b}"),
            _ => stage.into(),
        }
    }
    pub fn age(&self, epoch: u64) -> u64 {
        epoch.saturating_sub(self.updated_at.unwrap_or(epoch))
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Message {
    Notify {
        title: String,
        detail: String,
        tone: Tone,
    },
    Agent(Status),
    Clear(String),
}
pub fn clean(s: &str, max: usize) -> String {
    let value: String = s
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(c,
                    '\u{061c}'|'\u{200b}'..='\u{200f}'|'\u{2028}'..='\u{202e}'|
                    '\u{2060}'..='\u{206f}'|'\u{feff}'
                )
        })
        .take(max)
        .collect();
    value.trim().into()
}
fn name(s: &str) -> Option<String> {
    let value = clean(s, 33);
    if value.len() > 32
        || !value.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " _-".contains(c))
    {
        return None;
    }
    Some(match value.to_ascii_lowercase().as_str() {
        "claude code" | "claude-code" | "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "antigravity" => "Antigravity".into(),
        _ => value,
    })
}
pub fn file_name(file: &str) -> Option<String> {
    let base = file.strip_suffix(".json")?;
    if base.trim() != base || clean(base, 33) != base {
        return None;
    }
    let upper = base.to_ascii_uppercase();
    if matches!(&*upper, "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.as_bytes()[3].is_ascii_digit())
    {
        return None;
    }
    name(base)
}
impl Message {
    fn validate(self) -> Option<Self> {
        Some(match self {
            Self::Notify {
                title,
                detail,
                tone,
            } => {
                let title = clean(&title, 64);
                if title.is_empty() {
                    return None;
                }
                Self::Notify {
                    title,
                    detail: clean(&detail, 120),
                    tone,
                }
            }
            Self::Clear(n) => Self::Clear(name(&n)?),
            Self::Agent(mut a) => {
                a.name = name(&a.name)?;
                a.summary = clean(&a.summary, 120);
                match (a.step, a.total) {
                    (None, None) => {}
                    (Some(x), Some(y)) if x <= y && y > 0 && y <= 9999 => {}
                    _ => return None,
                }
                Self::Agent(a)
            }
        })
    }
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > LIMIT {
            return None;
        }
        serde_json::from_slice::<Self>(bytes).ok()?.validate()
    }
    pub fn drop_file(file: &str, bytes: &[u8], modified: u64, epoch: u64) -> Option<Self> {
        if bytes.len() > LIMIT {
            return None;
        }
        let mut a: Status = serde_json::from_slice(bytes).ok()?;
        if !file_name(file)?.eq_ignore_ascii_case(&name(&a.name)?) {
            return None;
        }
        let timestamp = a.updated_at.unwrap_or(modified);
        if timestamp > epoch {
            return None;
        }
        a.updated_at = Some(timestamp);
        if a.age(epoch) >= TTL {
            return None;
        }
        Self::Agent(a).validate()
    }
    pub fn parse(args: &[String]) -> Option<Self> {
        if args.iter().map(String::len).sum::<usize>() > LIMIT {
            return None;
        }
        let [flag, value, rest @ ..] = args else {
            return None;
        };
        let mut options = std::collections::BTreeMap::new();
        for pair in rest.chunks(2) {
            if options
                .insert(pair[0].as_str(), pair.get(1)?.as_str())
                .is_some()
            {
                return None;
            }
        }
        let result = match flag.as_str() {
            "--clear-agent" => Self::Clear(value.clone()),
            "--notify" => Self::Notify {
                title: value.clone(),
                detail: options.remove("--detail").unwrap_or_default().into(),
                tone: match options.remove("--tone").unwrap_or("info") {
                    "info" => Tone::Info,
                    "success" => Tone::Success,
                    "warn" => Tone::Warn,
                    _ => return None,
                },
            },
            "--agent" => {
                let (step, total) = if let Some(s) = options.remove("--step") {
                    let (a, b) = s.split_once('/')?;
                    (Some(a.parse().ok()?), Some(b.parse().ok()?))
                } else {
                    (None, None)
                };
                Self::Agent(Status {
                    name: value.clone(),
                    state: match options.remove("--state")? {
                        "working" => Stage::Working,
                        "waiting" => Stage::Waiting,
                        "done" => Stage::Done,
                        "error" => Stage::Error,
                        _ => return None,
                    },
                    summary: options.remove("--summary").unwrap_or_default().into(),
                    step,
                    total,
                    updated_at: None,
                })
            }
            _ => return None,
        };
        if !options.is_empty() {
            return None;
        }
        result.validate()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_unsafe_names_oversize_malformed_and_expired_drops() {
        for s in [
            "../a.json",
            "x:y.json",
            "a\\b.json",
            "NUL.json",
            "com1.json",
            "a.exe.json",
            "a .json",
            "a\n.json",
        ] {
            assert!(file_name(s).is_none(), "{s}")
        }
        let data = br#"{"name":"Codex","state":"working","step":1,"total":2,"updated_at":500}"#;
        assert!(Message::drop_file("codex.json", data, 5, 2299).is_some());
        assert!(Message::drop_file("other.json", data, 5, 2299).is_none());
        assert!(Message::drop_file("codex.json", data, 5, 2300).is_none());
        assert!(Message::decode(&[0; 4097]).is_none());
        assert!(Message::decode(br#"{"agent":{"name":"A","state":"working","step":2}}"#).is_none());
        assert!(
            Message::decode(br#"{"agent":{"name":"A","state":"done","prompt":"private"}}"#)
                .is_none()
        );
    }
    #[test]
    fn cli_roundtrip_strips_controls_and_checks_flags_and_ratios() {
        let args = |s: &str| Message::parse(&s.split(' ').map(String::from).collect::<Vec<_>>());
        for s in [
            "--notify Hi --tone urgent",
            "--agent X --state done --step 6/5",
            "--agent X --state done --step 0/0",
            "--agent X --state done --state error",
            "--notify Hi --detail",
            "--clear-agent ../x",
        ] {
            assert!(args(s).is_none())
        }
        let msg = args("--notify Ok\n\u{202e} --tone success --detail test").unwrap();
        assert_eq!(
            msg,
            args("--notify Ok --tone success --detail test").unwrap()
        );
        assert_eq!(
            Message::decode(&serde_json::to_vec(&msg).unwrap()),
            Some(msg)
        );
    }
}
