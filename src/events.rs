use crate::{folder, home, Res};
use chrono::{Local, NaiveDateTime};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
};
pub type Events = BTreeSet<(i64, String)>;
pub fn parse(line: &str) -> Option<(i64, String)> {
    let (_, tag) = line.split_once("Event Fired] {\"name\":\"")?;
    let (what, _) = tag.split_once('"')?;
    if !matches!(
        what,
        "kill"
            | "death"
            | "assist"
            | "headshot"
            | "match_start"
            | "match_end"
            | "spike_defused"
            | "spike_detonated"
    ) {
        return None;
    }
    let t = NaiveDateTime::parse_from_str(line.get(..23)?, "%Y-%m-%d %H:%M:%S,%3f")
        .ok()?
        .and_local_timezone(Local)
        .single()?;
    Some((t.timestamp_millis(), what.into()))
}
pub fn logs() -> PathBuf {
    home().join(r"Overwolf\Log\Apps\Valorant Tracker")
}
pub fn read_log(p: &Path, ev: &mut Events) {
    if let Ok(f) = fs::File::open(p) {
        for raw in BufReader::new(f).split(b'\n').map_while(Result::ok) {
            if let Ok(s) = std::str::from_utf8(&raw) {
                if let Some(e) = parse(s) {
                    ev.insert(e);
                }
            }
        }
    }
}
pub fn recording() -> bool {
    let s = fs::read_to_string(home().join(r"VCRecorder\bin\status.txt")).unwrap_or_default();
    s.contains("録画中") || s.contains("バッファON")
}
pub fn mark() -> Res<()> {
    let active = recording()
        || fs::read_dir(folder()?)?.flatten().any(|f| {
            video(&f.path()).is_some()
                && f.metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|m| m.elapsed().ok())
                    .is_some_and(|x| x.as_secs() < 12)
        });
    if !active {
        return Err("no recording".into());
    }
    append(&format!("{}\tmark\n", Local::now().timestamp_millis()))
}
fn append(line: &str) -> Res<()> {
    let mut f = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder()?.join(".cuedeck.tsv"))?;
    f.write_all(line.as_bytes())?;
    Ok(())
}
pub fn collect() -> Res<Events> {
    let mut all = Events::new();
    if let Ok(text) = fs::read_to_string(folder()?.join(".cuedeck.tsv")) {
        for line in text.lines() {
            if let Some((num, label)) = line.split_once('\t') {
                if let Ok(t) = num.parse::<i64>() {
                    if label.len() < 24 && label.chars().all(|x| x.is_ascii_lowercase() || x == '_')
                    {
                        all.insert((t, label.to_owned()));
                    }
                }
            }
        }
    }
    if let Ok(files) = fs::read_dir(logs()) {
        for f in files.flatten() {
            let n = f.file_name();
            let n = n.to_string_lossy();
            if n.starts_with("background.html.") && n.ends_with(".log") {
                read_log(&f.path(), &mut all);
            }
        }
    }
    Ok(all)
}
// Preserve only event time and type while recording, including replay buffer windows.
pub struct Watch {
    start: i64,
    seen: Events,
    last: Option<std::time::SystemTime>,
}
impl Watch {
    pub fn new() -> Self {
        Self {
            start: 0,
            seen: Events::new(),
            last: None,
        }
    }
    pub fn poll(&mut self) -> Res<()> {
        let active = recording();
        if !active && self.start == 0 {
            return Ok(());
        }
        if self.start == 0 {
            self.start = Local::now().timestamp_millis() - 6000
        }
        let p = logs().join("background.html.log");
        if let Some(t) = fs::metadata(&p)
            .and_then(|m| m.modified())
            .ok()
            .filter(|t| Some(*t) != self.last)
        {
            let mut events = Events::new();
            read_log(&p, &mut events);
            let mut lines = String::new();
            for (ms, k) in events {
                if ms >= self.start && self.seen.insert((ms, k.clone())) {
                    lines.push_str(&format!("{}\t{}\n", ms, k))
                }
            }
            if !lines.is_empty() {
                append(&lines)?
            }
            self.last = Some(t);
        }
        if !active {
            *self = Self::new()
        }
        Ok(())
    }
}
pub fn video(p: &Path) -> Option<(i64, bool)> {
    let n = p.file_stem()?.to_str()?;
    if n.starts_with("VCPart_") || !supported(p) {
        return None;
    }
    let clip = n.starts_with("Clip ");
    for (i, c) in n.char_indices() {
        if !c.is_ascii_digit() {
            continue;
        }
        if let Some(stamp) = n.get(i..i + 19) {
            for fmt in [
                "%Y-%m-%d %H-%M-%S",
                "%Y-%m-%d_%H-%M-%S",
                "%Y-%m-%d %H.%M.%S",
            ] {
                if let Ok(dt) = NaiveDateTime::parse_from_str(stamp, fmt) {
                    let sub = if clip {
                        n.get(i + 19..i + 23)?
                            .strip_prefix('-')?
                            .parse::<i64>()
                            .ok()?
                    } else {
                        0
                    };
                    return Some((
                        dt.and_local_timezone(Local).single()?.timestamp_millis() + sub,
                        clip,
                    ));
                }
            }
        }
    }
    None
}
pub fn supported(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e.to_ascii_lowercase().as_str(),
            "mkv" | "mp4" | "webm" | "mov" | "m4v"
        )
    })
}
fn scan(root: &Path, dir: &Path, rows: &mut Vec<Value>) -> Res<()> {
    for f in fs::read_dir(dir)?.flatten() {
        let path = f.path();
        let Some(kind) = f.file_type().ok() else {
            continue;
        };
        let name = f.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.starts_with("VCPart_") {
            continue;
        }
        if kind.is_dir() && root == dir && !path.is_symlink() {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if f.metadata()
                    .map_or(true, |m| m.file_attributes() & 0x400 != 0)
                {
                    continue;
                }
            }
            let _ = scan(root, &path, rows);
            continue;
        }
        if !kind.is_file() || !supported(&path) {
            continue;
        }
        let Some(m) = f.metadata().ok() else { continue };
        let end = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |t| t.as_millis() as i64);
        let (t, clip) = video(&path).unwrap_or((0, false));
        let rel = path
            .strip_prefix(root)?
            .to_string_lossy()
            .replace('\\', "/");
        use std::os::windows::fs::OpenOptionsExt;
        let busy = fs::OpenOptions::new()
            .read(true)
            .share_mode(5)
            .open(&path)
            .is_err();
        rows.push(json!({"name":rel,"inUse":busy,"t":t,"end":end,"clip":clip,"size":m.len(),"game":crate::games::game(&rel)}));
    }
    Ok(())
}
pub fn index(root: &Path, mut ev: Events) -> Res<Value> {
    let mut rows = vec![];
    scan(root, root, &mut rows)?;
    if !cfg!(test) {
        crate::history::add(&mut rows);
    }
    rows.sort_by_key(|v| {
        std::cmp::Reverse(if v["t"] == 0 {
            v["end"].as_i64()
        } else {
            v["t"].as_i64()
        })
    });
    let first = rows
        .iter()
        .filter_map(|v| v["t"].as_i64().filter(|t| *t > 0))
        .min();
    let mut games = if let Some(t) = first.filter(|_| !cfg!(test)) {
        crate::games::import(
            &home().join(r"Overwolf\Log\Apps\Outplayed"),
            &mut ev,
            t - 86400000,
            Local::now().timestamp_millis(),
        )
    } else {
        vec![]
    };
    let windows: Vec<_> = rows
        .iter()
        .filter_map(|f| {
            let start = f["t"].as_i64().filter(|v| *v > 0)?;
            Some(if f["clip"] == true {
                (start - 1800000, start)
            } else {
                (start, f["end"].as_i64()?.min(start + 86400000))
            })
        })
        .collect();
    let recorded = |t: i64| windows.iter().any(|(a, b)| *a <= t && t <= *b);
    games.retain(|(t, _)| recorded(*t));
    ev.retain(|(t, _)| recorded(*t));
    let mut list = Vec::new();
    for (ms, label) in &ev {
        if label == "headshot"
            && ev
                .range((ms.saturating_sub(250), String::new())..=(*ms, String::from("z")))
                .any(|(_, e)| e == "kill")
        {
            continue;
        }
        if label == "kill"
            && ev
                .range((*ms, String::new())..=(ms.saturating_add(250), String::from("z")))
                .any(|(_, e)| e == "headshot")
        {
            list.push((*ms, "headshot"));
        } else {
            list.push((*ms, label.as_str()));
        }
    }
    Ok(json!({"files":rows,"events":list,"games":games}))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn own_events() {
        let s="2025-06-10 12:00:08,100 (INFO) [Overwolf | Event Fired] {\"name\":\"kill\",\"data\":\"5\"}";
        assert_eq!(parse(s).unwrap().1, "kill");
        assert!(parse(&s.replace("kill", "kill_feed")).is_none());
        assert!(parse(&s.replace("Event Fired", "Info Update")).is_none());
        assert!(parse("not an event").is_none());
    }
    #[test]
    fn recording_time() {
        assert!(video(Path::new("2025-06-10 12-00-48.mkv")).is_some());
        assert!(
            video(Path::new("Clip 2025-06-10 12-00-48-246.mkv"))
                .unwrap()
                .1
        );
        assert!(video(Path::new("VCPart_015 2025-06-10 12-00-48.mkv")).is_none())
    }
    #[test]
    fn timeline_fixture() {
        let root = std::env::temp_dir().join(format!("cue-tests-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let p = root.join("2025-06-10 12-00-40.mkv");
        fs::write(&p, b"").unwrap();
        let (start, _) = video(&p).unwrap();
        let mut ev = Events::new();
        for (t, k) in [
            (8100, "kill"),
            (8110, "headshot"),
            (9000, "death"),
            (12000, "mark"),
            (16000, "kill"),
        ] {
            ev.insert((start + t, k.to_string()));
        }
        let data = index(&root, ev).unwrap();
        assert_eq!(data["files"][0]["t"], start);
        assert_eq!(
            data["events"],
            json!([
                [start + 8100, "headshot"],
                [start + 9000, "death"],
                [start + 12000, "mark"],
                [start + 16000, "kill"]
            ])
        );
        fs::remove_file(p).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
