use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 这一包该放进哪个对局目录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PacketRoute {
    /// 还没有对局号，或这一包不属于正在记录的那场。
    Skip,
    /// 正在记录的那场已经结束。这一包本身不写入。
    Close,
    /// 写入该对局号的目录。没有对局号时，沿用当前这场。
    Store(String),
}

/// 按对局号把原始收包落到磁盘。正文按收到的字节原样保存，不重新序列化。
pub struct MatchRecorder {
    root: PathBuf,
    active_id: Option<String>,
    next_seq: u64,
    written: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPacket {
    pub path: PathBuf,
    pub opened_match: Option<String>,
    pub closed_match: Option<(String, u64)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    Skipped,
    Closed { match_id: String, packets: u64 },
    Stored(StoredPacket),
}

impl MatchRecorder {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            active_id: None,
            next_seq: 1,
            written: 0,
        }
    }

    pub fn record(&mut self, body: &[u8], value: &Value) -> io::Result<Recorded> {
        match route_packet(self.active_id.as_deref(), value) {
            PacketRoute::Skip => Ok(Recorded::Skipped),
            PacketRoute::Close => Ok(self.close()),
            PacketRoute::Store(id) => {
                let mut closed_match = None;
                let mut opened_match = None;
                if self.active_id.as_deref() != Some(id.as_str()) {
                    if let Some(previous) = self.active_id.clone() {
                        let packets = self.written;
                        closed_match = Some((previous, packets));
                    }
                    self.open_match(&id)?;
                    opened_match = Some(id);
                }
                let path = self.write_packet(body, value)?;
                Ok(Recorded::Stored(StoredPacket {
                    path,
                    opened_match,
                    closed_match,
                }))
            }
        }
    }

    fn close(&mut self) -> Recorded {
        let Some(match_id) = self.active_id.take() else {
            return Recorded::Skipped;
        };
        let packets = self.written;
        self.written = 0;
        self.next_seq = 1;
        Recorded::Closed { match_id, packets }
    }

    fn open_match(&mut self, id: &str) -> io::Result<()> {
        let dir = self.root.join(id);
        fs::create_dir_all(&dir)?;
        self.next_seq = next_sequence(&dir)?;
        self.active_id = Some(id.to_string());
        self.written = 0;
        Ok(())
    }

    fn write_packet(&mut self, body: &[u8], value: &Value) -> io::Result<PathBuf> {
        let id = self
            .active_id
            .as_deref()
            .ok_or_else(|| io::Error::other("没有打开的对局目录"))?;
        let dir = self.root.join(id);
        let seq = self.next_seq;
        let file_name = format!("{seq:06}.json");
        let path = dir.join(&file_name);
        let mut file = OpenOptions::new().create_new(true).write(true).open(&path)?;
        file.write_all(body)?;
        append_manifest(&dir, seq, &file_name, body.len(), value)?;
        self.next_seq += 1;
        self.written += 1;
        Ok(path)
    }
}

pub fn route_packet(active_match: Option<&str>, value: &Value) -> PacketRoute {
    if let Some(id) = match_id(value) {
        return PacketRoute::Store(id);
    }
    match active_match {
        None => PacketRoute::Skip,
        Some(_) if left_match(value) => PacketRoute::Close,
        Some(id) => PacketRoute::Store(id.to_string()),
    }
}

/// 对局号来自 `map.matchid`。`0`、空字符串和不能当作目录名的值都不当作一场对局。
pub fn match_id(value: &Value) -> Option<String> {
    let raw = value.pointer("/map/matchid")?;
    let text = match raw {
        Value::String(text) => text.trim().to_string(),
        Value::Number(number) => {
            if let Some(value) = number.as_i64() {
                value.to_string()
            } else {
                number.as_u64()?.to_string()
            }
        }
        _ => return None,
    };
    if text.is_empty() || text == "0" {
        return None;
    }
    if text == "." || text == ".." {
        return None;
    }
    if !text
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
    {
        return None;
    }
    Some(text)
}

fn left_match(value: &Value) -> bool {
    if value
        .pointer("/player/activity")
        .and_then(Value::as_str)
        .is_some_and(|activity| matches!(activity, "menu" | "textinput"))
    {
        return true;
    }
    match value.pointer("/map/game_state").and_then(Value::as_str) {
        Some(state) => !is_match_state(state),
        None => false,
    }
}

fn is_match_state(state: &str) -> bool {
    matches!(
        state,
        "DOTA_GAMERULES_STATE_WAIT_FOR_PLAYERS_TO_LOAD"
            | "DOTA_GAMERULES_STATE_HERO_SELECTION"
            | "DOTA_GAMERULES_STATE_STRATEGY_TIME"
            | "DOTA_GAMERULES_STATE_TEAM_SHOWCASE"
            | "DOTA_GAMERULES_STATE_PRE_GAME"
            | "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS"
            | "DOTA_GAMERULES_STATE_POST_GAME"
            | "DOTA_GAMERULES_STATE_DISCONNECT"
    )
}

fn next_sequence(dir: &Path) -> io::Result<u64> {
    let mut max = 0_u64;
    if !dir.exists() {
        return Ok(1);
    }
    for entry in fs::read_dir(dir)? {
        let name = entry?.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        if stem.len() == 6
            && stem.chars().all(|ch| ch.is_ascii_digit())
            && let Ok(seq) = stem.parse::<u64>()
        {
            max = max.max(seq);
        }
    }
    Ok(max.saturating_add(1))
}

fn append_manifest(
    dir: &Path,
    seq: u64,
    file: &str,
    bytes: usize,
    value: &Value,
) -> io::Result<()> {
    let received_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis())
        .unwrap_or(0);
    let line = serde_json::json!({
        "seq": seq,
        "file": file,
        "bytes": bytes,
        "received_unix_ms": received_unix_ms,
        "game_state": value.pointer("/map/game_state").and_then(Value::as_str),
        "clock_time": value.pointer("/map/clock_time"),
        "matchid": value.pointer("/map/matchid"),
    });
    let mut manifest = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("manifest.jsonl"))?;
    writeln!(manifest, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn in_progress(match_id: &str) -> Value {
        json!({
            "map": {
                "matchid": match_id,
                "game_state": "DOTA_GAMERULES_STATE_GAME_IN_PROGRESS",
                "clock_time": 12
            }
        })
    }

    #[test]
    fn menu_packets_wait_until_a_match_id_appears() {
        assert_eq!(
            route_packet(None, &json!({"map": {"game_state": "DOTA_GAMERULES_STATE_INIT"}})),
            PacketRoute::Skip
        );
        assert_eq!(route_packet(None, &json!({"map": {"matchid": "0"}})), PacketRoute::Skip);
        assert_eq!(route_packet(None, &json!({"map": {"matchid": 0}})), PacketRoute::Skip);
        assert_eq!(
            route_packet(None, &in_progress("8123456789")),
            PacketRoute::Store("8123456789".to_string())
        );
    }

    #[test]
    fn numeric_match_id_is_kept_and_unsafe_names_are_dropped() {
        assert_eq!(
            match_id(&json!({"map": {"matchid": 42}})),
            Some("42".to_string())
        );
        assert_eq!(match_id(&json!({"map": {"matchid": "../etc"}})), None);
        assert_eq!(match_id(&json!({"map": {"matchid": ".."}})), None);
    }

    #[test]
    fn packets_without_an_id_stay_with_the_open_match_until_the_menu() {
        let active = Some("42");
        assert_eq!(
            route_packet(
                active,
                &json!({"map": {"game_state": "DOTA_GAMERULES_STATE_POST_GAME", "clock_time": 1800}})
            ),
            PacketRoute::Store("42".to_string())
        );
        assert_eq!(
            route_packet(active, &json!({"map": {"clock_time": 1801}})),
            PacketRoute::Store("42".to_string())
        );
        assert_eq!(
            route_packet(active, &json!({"player": {"activity": "menu"}})),
            PacketRoute::Close
        );
        assert_eq!(
            route_packet(
                active,
                &json!({"map": {"game_state": "DOTA_GAMERULES_STATE_INIT"}})
            ),
            PacketRoute::Close
        );
    }

    #[test]
    fn raw_bodies_are_stored_by_match_and_numbering_continues() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("dota2-tips-capture-{nanos}"));
        let _ = fs::remove_dir_all(&root);
        let mut recorder = MatchRecorder::new(&root);

        let first = br#"{"map":{"matchid":"42","game_state":"DOTA_GAMERULES_STATE_PRE_GAME","clock_time":-20}}"#;
        let first_value = serde_json::from_slice::<Value>(first).unwrap();
        let stored = recorder.record(first, &first_value).unwrap();
        let Recorded::Stored(stored) = stored else {
            panic!("expected the first match packet to be stored");
        };
        assert_eq!(stored.opened_match.as_deref(), Some("42"));
        assert_eq!(fs::read(&stored.path).unwrap(), first);

        let second = br#"{"map":{"game_state":"DOTA_GAMERULES_STATE_GAME_IN_PROGRESS","clock_time":1},"items":{"slot0":{"name":"item_blink"}}}"#;
        let second_value = serde_json::from_slice::<Value>(second).unwrap();
        let stored = recorder.record(second, &second_value).unwrap();
        let Recorded::Stored(stored) = stored else {
            panic!("expected the in-match packet to stay in the same folder");
        };
        assert!(stored.opened_match.is_none());
        assert_eq!(stored.path.file_name().unwrap(), "000002.json");
        assert_eq!(fs::read(&stored.path).unwrap(), second);

        let menu = json!({"player": {"activity": "menu"}});
        assert_eq!(
            recorder.record(b"{}", &menu).unwrap(),
            Recorded::Closed {
                match_id: "42".to_string(),
                packets: 2
            }
        );
        assert!(!root.join("42").join("000003.json").exists());

        let mut again = MatchRecorder::new(&root);
        let third = br#"{"map":{"matchid":"42","game_state":"DOTA_GAMERULES_STATE_POST_GAME"}}"#;
        let third_value = serde_json::from_slice::<Value>(third).unwrap();
        let stored = again.record(third, &third_value).unwrap();
        let Recorded::Stored(stored) = stored else {
            panic!("expected an existing match folder to keep growing");
        };
        assert_eq!(stored.path.file_name().unwrap(), "000003.json");
        assert_eq!(fs::read(&stored.path).unwrap(), third);

        let next = br#"{"map":{"matchid":"99","game_state":"DOTA_GAMERULES_STATE_PRE_GAME"}}"#;
        let next_value = serde_json::from_slice::<Value>(next).unwrap();
        let stored = again.record(next, &next_value).unwrap();
        let Recorded::Stored(stored) = stored else {
            panic!("expected a new match id to open its own folder");
        };
        assert_eq!(stored.closed_match, Some(("42".to_string(), 1)));
        assert_eq!(stored.opened_match.as_deref(), Some("99"));
        assert_eq!(stored.path.parent().unwrap(), root.join("99"));
        assert_eq!(fs::read(&stored.path).unwrap(), next);

        let manifest = fs::read_to_string(root.join("42").join("manifest.jsonl")).unwrap();
        assert_eq!(manifest.lines().count(), 3);
        assert!(manifest.contains("\"file\":\"000001.json\""));
        assert!(manifest.contains("\"bytes\":"));

        let _ = fs::remove_dir_all(&root);
    }
}
