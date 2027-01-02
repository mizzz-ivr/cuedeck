use crate::Res;
use serde_json::{json, Value};
use std::{
    fs::OpenOptions,
    io::{BufRead, BufReader, Read, Write},
    os::windows::fs::OpenOptionsExt,
};
pub(crate) fn call(resource: &str, method: &str, args: Value) -> Res<Value> {
    let mut f = OpenOptions::new()
        .read(true)
        .write(true)
        .security_qos_flags(0x100000)
        .open(r"\\.\pipe\slobs")
        .map_err(|_| "Streamlabs Desktop に接続できません。先に起動してください。")?;
    writeln!(
        f,
        "{}",
        json!({"jsonrpc":"2.0","id":1,"method":method,"params":{"resource":resource,"args":args}})
    )?;
    let mut reader = BufReader::new(f.take(8 * 1024 * 1024));
    for _ in 0..8 {
        let mut line = String::new();
        reader.read_line(&mut line)?;
        let mut r: Value = serde_json::from_str(&line)?;
        if !r["error"].is_null() {
            return Err("Streamlabs API error".into());
        }
        if r["result"]["_type"] == "PROMISE" {
            continue;
        }
        if r["result"]["_type"] == "EVENT" {
            return Ok(r["result"]["data"].take());
        }
        return Ok(r["result"].take());
    }
    Err("Streamlabs response unavailable".into())
}
fn model() -> Res<Value> {
    call("StreamingService", "getModel", json!([]))
}
fn sources() -> Res<Vec<Value>> {
    let a = call("AudioService", "getSources", json!([]))?;
    Ok(a.as_array().ok_or("音源を取得できません")?.iter().filter(|s|s["resourceId"].as_str().is_some_and(|v|v.starts_with("AudioSource[")) && s["audioMixers"].is_number()).map(|s|json!({"id":s["resourceId"],"name":s["name"],"mask":s["audioMixers"],"muted":s["muted"]})).collect())
}
pub fn handle(q: &Value) -> Res<Value> {
    let m = model()?;
    match q["cmd"].as_str() {
        Some("start" | "stop") => {
            let expected = if q["cmd"] == "start" {
                "offline"
            } else {
                "recording"
            };
            if m["recordingStatus"] != expected || m["streamingStatus"] != "offline" {
                return Err("状態が変わったか配信中です。再確認してください".into());
            }
            call("StreamingService", "toggleRecording", json!([]))?;
            for _ in 0..15 {
                std::thread::sleep(std::time::Duration::from_millis(300));
                if model()?["recordingStatus"]
                    == if expected == "offline" {
                        "recording"
                    } else {
                        "offline"
                    }
                {
                    return Ok(json!("録画状態を変更しました"));
                }
            }
            Err("処理中です。Streamlabs の状態を確認してください".into())
        }
        Some("tracks") => {
            if ["streamingStatus", "recordingStatus", "replayBufferStatus"]
                .iter()
                .any(|k| m[*k] != "offline")
            {
                return Err("録画・配信・バッファを停止してから変更してください".into());
            }
            let current = sources()?;
            let mut changes = vec![];
            for row in q["rows"].as_array().ok_or("tracks")? {
                let old = current
                    .iter()
                    .find(|s| s["id"] == row["id"] && s["mask"] == row["old"])
                    .ok_or("音源が変わりました。再確認してください")?;
                let mask = row["mask"].as_u64().filter(|n| *n <= 63).ok_or("mask")?;
                if old["mask"] != mask {
                    changes.push((
                        old["id"].as_str().ok_or("source")?,
                        old["mask"].clone(),
                        mask,
                    ))
                }
            }
            let set =
                |id: &str, mask: Value| call(id, "setSettings", json!([{"audioMixers":mask}]));
            for (i, (id, _, mask)) in changes.iter().enumerate() {
                if set(id, json!(mask)).is_err() {
                    for (k, v, _) in changes[..=i].iter().rev() {
                        let _ = set(k, v.clone());
                    }
                    return Err("変更失敗。復元を試みました。Streamlabs で確認してください".into());
                }
            }
            let after = sources()?;
            if changes
                .iter()
                .any(|(id, _, mask)| !after.iter().any(|s| s["id"] == *id && s["mask"] == *mask))
            {
                for (k, v, _) in changes.iter().rev() {
                    let _ = set(k, v.clone());
                }
                return Err("変更を検証できません。復元を試みました".into());
            }
            Ok(json!("割り当てを確認しました"))
        }
        Some("studio") => Ok(
            json!({"record":m["recordingStatus"],"stream":m["streamingStatus"],"sources":sources()?}),
        ),
        _ => Err("unknown".into()),
    }
}
