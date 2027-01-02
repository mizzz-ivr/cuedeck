use crate::{data, recording};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
};

fn offset(s: &str) -> Option<i64> {
    let mut it = s.strip_prefix('[')?.split([':', '.']);
    let mut ms = 0;
    for unit in [86400000, 3600000, 60000, 1000, 1] {
        ms += it.next()?.parse::<i64>().ok()?.checked_mul(unit)?;
    }
    Some(ms)
}
fn changes(line: &str) -> Option<String> {
    let raw = line
        .split_once("Update called with source id: ")?
        .1
        .split_once(", ")?
        .1;
    let v: Value = serde_json::from_str(raw).ok()?;
    if v.as_object()?.len() != 2 || v["priority"] != 2 {
        return None;
    }
    let exe = v["window"].as_str()?.rsplit(':').next()?;
    Some(exe.to_owned())
}
type Span = (i64, i64, String, bool);
fn log_spans(rows: &[Value]) -> Vec<Span> {
    let mut out = vec![];
    let Some(app) = std::env::var_os("APPDATA") else {
        return out;
    };
    let path = PathBuf::from(app).join(r"slobs-client\node-obs\logs");
    let catalog: std::collections::HashSet<_> = recording::catalog()
        .into_iter()
        .map(|s| s.to_lowercase())
        .collect();
    for file in fs::read_dir(path).into_iter().flatten().flatten() {
        if !file.file_name().to_string_lossy().ends_with(".txt") {
            continue;
        }
        let Ok(f) = fs::File::open(file.path()) else {
            continue;
        };
        let mut history = vec![];
        let mut records = vec![];
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            if !line.contains("Writing file '") && !line.contains("Update called with source id: ")
            {
                continue;
            }
            let Some(t) = offset(&line) else { continue };
            if let Some(exe) = changes(&line) {
                if exe == "VC-NoGame.exe" || catalog.contains(&exe.to_lowercase()) {
                    history.push((t, exe))
                }
            } else if let Some((_, n)) =
                line.split_once("[ffmpeg muxer: 'recording'] Writing file '")
            {
                let name = n
                    .trim_end_matches('.')
                    .trim_end_matches('\'')
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or("");
                if let Some(row) = rows.iter().find(|r| {
                    r["name"] == name && r["t"].as_i64().unwrap_or(0) > 0 && r["clip"] == false
                }) {
                    records.push((
                        t,
                        row["t"].as_i64().unwrap(),
                        row["end"].as_i64().unwrap_or(0),
                    ));
                }
            }
        }
        for (base, start, end) in records {
            for (i, (at, exe)) in history.iter().enumerate() {
                if exe == "VC-NoGame.exe" {
                    continue;
                }
                let a = (start + at - base).max(start);
                let b = history
                    .get(i + 1)
                    .map_or(end, |x| end.min(start + x.0 - base));
                if b > a && b - start <= 86400000 {
                    out.push((a, b, exe.clone(), true))
                }
            }
        }
    }
    out
}
pub fn add(rows: &mut [Value]) {
    let mut spans = vec![];
    if recording::linked() {
        spans = log_spans(rows)
    }
    if let Ok(f) = fs::File::open(data().join("sessions.jsonl")) {
        for line in BufReader::new(f).lines().map_while(Result::ok) {
            if let Ok((a, b, n)) = serde_json::from_str::<(i64, i64, String)>(&line) {
                if b > a && b - a <= 30000 && recording::valid(&n) {
                    spans.push((a, b, n, false))
                }
            }
        }
    }
    spans.sort_by_key(|s| s.0);
    for f in rows {
        let t = f["t"].as_i64().unwrap_or(0);
        if t <= 0 {
            continue;
        }
        let (start, end) = if f["clip"] == true {
            (t - 1800000, t)
        } else {
            (t, f["end"].as_i64().unwrap_or(0))
        };
        let mut list: Vec<Span> = vec![];
        for (a, b, n, estimated) in &spans {
            let a = start.max(*a);
            let b = end.min(*b);
            if b <= a {
                continue;
            }
            if let Some(last) = list.last_mut() {
                if last.2 == *n && last.3 == *estimated && last.1 + 3000 >= a {
                    last.1 = last.1.max(b);
                    continue;
                }
            }
            list.push((a, b, n.clone(), *estimated))
        }
        if list.iter().any(|x| !x.3) {
            list.retain(|x| !x.3)
        }
        f["sessions"] = json!(list);
    }
}

#[derive(Default)]
pub struct Journal(Option<(i64, String)>);
impl Journal {
    pub fn sample(&mut self, active: Option<&str>) {
        let now = chrono::Utc::now().timestamp_millis();
        if let Some((start, name)) = &self.0 {
            if active == Some(name.as_str()) && now - start < 10000 {
                return;
            }
            if now > *start && now - start <= 30000 {
                if let Ok(mut out) = fs::OpenOptions::new()
                    .append(true)
                    .create(true)
                    .open(data().join("sessions.jsonl"))
                {
                    let _ = writeln!(out, "{}", json!([start, now, name]));
                }
            }
        }
        self.0 = active.map(|s| (now, s.to_owned()));
    }
}
#[test]
fn capture_clock() {
    assert_eq!(offset("[000:17:10:39.115.709.200]"), Some(61839115));
    assert_eq!(
        changes(
            r#"Update called with source id: 44, {"window":"demo:win:gakumas.exe","priority":2}"#
        )
        .as_deref(),
        Some("gakumas.exe")
    );
}
