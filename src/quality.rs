use crate::{data, recording, studio::call, Res};
use serde_json::{json, Value};
use std::fs;
fn idle() -> Res<()> {
    let m = call("StreamingService", "getModel", json!([]))?;
    if ["streamingStatus", "recordingStatus", "replayBufferStatus"]
        .iter()
        .any(|k| m[*k] != "offline")
    {
        return Err("録画・リプレイ・配信中は画質変更を保留します".into());
    }
    Ok(())
}
pub fn validate(p: &Value) -> Res<()> {
    if !matches!(p["fps"].as_u64(), Some(30 | 60))
        || !matches!(p["cqp"].as_u64(), Some(14..=32))
        || !matches!(p["kbps"].as_u64(), Some(3000..=60000))
    {
        return Err("画質設定が範囲外です".into());
    }
    Ok(())
}
fn read() -> Res<Value> {
    let m = call("OutputSettingsService", "getSettings", json!([]))?;
    let enc = &m["recording"]["encoder"];
    if m["mode"] != "Advanced" || m["recording"]["isSameAsStream"] != false || !enc.is_string() {
        return Err("詳細出力・独立録画エンコーダーが必要です".into());
    }
    let e = call(
        "OutputSettingsService",
        "getRecordingVideoEncoderSettings",
        json!(["Advanced", enc]),
    )?;
    let v = call("VideoSettingsService", "formatVideoSettings", json!([]))?;
    let mode = e["rate_control"].as_str().ok_or("rate control")?;
    let (key, value) = match mode {
        "CQP" => ("Reccqp", &e["cqp"]),
        "CBR" | "VBR" => ("Recbitrate", &e["bitrate"]),
        _ => return Err("未対応のエンコーダーです".into()),
    };
    if !value.is_u64()
        || v["outputRes"] != "1920x1080"
        || !matches!(v["fpsNum"].as_u64(), Some(30 | 60))
        || v["fpsDen"] != 1
    {
        return Err("1080p 30/60fps のみ対応です".into());
    }
    Ok(json!({"encoder":enc,"key":key,"value":value,"fps":v["fpsNum"],"mode":mode}))
}
fn change(target: &Value) -> Res<()> {
    idle()?;
    let current = read()?;
    if current["encoder"] != target["encoder"]
        || current["key"] != target["key"]
        || !target["value"].is_u64()
        || !matches!(target["fps"].as_u64(), Some(30 | 60))
    {
        return Err("エンコーダーを確認してください".into());
    }
    if current["value"] != target["value"] {
        call(
            "SettingsService",
            "setSettingValue",
            json!(["Output", target["key"], target["value"]]),
        )?;
    }
    if current["fps"] != target["fps"] {
        idle()?;
        call(
            "VideoSettingsService",
            "updateVideoSettings",
            json!([{"outputWidth":1920,"outputHeight":1080,"fpsNum":target["fps"],"fpsDen":1}]),
        )?;
    }
    if read()? != *target {
        return Err("画質を検証できません".into());
    }
    Ok(())
}
pub fn restore() -> Res<()> {
    let file = data().join("previous-quality.json");
    if file.exists() {
        let old: Value = serde_json::from_slice(&fs::read(&file)?)?;
        change(&old)?;
        fs::remove_file(file)?
    }
    Ok(())
}
pub fn apply(name: &str) -> Res<()> {
    restore()?;
    let config = recording::config()?;
    let Some((_, p)) = config["profiles"]
        .as_object()
        .and_then(|all| all.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)))
    else {
        return Ok(());
    };
    validate(p)?;
    idle()?;
    let old = read()?;
    let mut target = old.clone();
    target["fps"] = p["fps"].clone();
    target["value"] = p[if old["mode"] == "CQP" { "cqp" } else { "kbps" }].clone();
    if old == target {
        return Ok(());
    }
    let tmp = data().join("previous-quality.tmp");
    fs::write(&tmp, serde_json::to_vec(&old)?)?;
    fs::rename(tmp, data().join("previous-quality.json"))?;
    if let Err(e) = change(&target) {
        let _ = restore();
        return Err(e);
    }
    Ok(())
}
#[test]
fn profiles() {
    assert!(validate(&json!({"fps":60,"cqp":20,"kbps":18000})).is_ok());
    assert!(validate(&json!({"fps":120,"cqp":10,"kbps":-1})).is_err())
}
