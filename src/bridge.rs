use crate::{events, studio, Res};
use serde_json::{json, Value};
use std::{
    fs,
    net::TcpListener,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};
use tungstenite::Message;
pub fn tool(name: &str) -> Option<PathBuf> {
    let mut dirs = vec![std::env::current_exe().ok()?.parent()?.to_owned()];
    dirs.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    // A running installer and Stream Deck may still have the old PATH.
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = PathBuf::from(local).join(r"Microsoft\WinGet");
        dirs.push(base.join("Links"));
        for pkg in ["Gyan.FFmpeg.Essentials", "Gyan.FFmpeg"] {
            let pkg = base
                .join("Packages")
                .join(format!("{pkg}_Microsoft.Winget.Source_8wekyb3d8bbwe"));
            if let Ok(entries) = fs::read_dir(pkg) {
                for item in entries.flatten() {
                    if item.file_name().to_string_lossy().starts_with("ffmpeg-") {
                        dirs.push(item.path().join("bin"));
                    }
                }
            }
        }
    }
    dirs.into_iter()
        .filter(|p| p.is_absolute() && !p.to_string_lossy().starts_with(r"\\"))
        .map(|p| p.join(name))
        .find(|p| p.is_file())
}
fn input(root: &Path, q: &Value) -> Res<PathBuf> {
    let name = q["name"].as_str().ok_or("name")?;
    if name.contains(['\\', ':'])
        || name.split('/').any(|s| s.starts_with('.') || s.is_empty())
        || name.split('/').count() > 2
    {
        return Err("path".into());
    }
    let path = root.join(name);
    if !path.is_file()
        || !crate::events::supported(&path)
        || !path.canonicalize()?.starts_with(root.canonicalize()?)
    {
        return Err("動画が見つかりません".into());
    }
    Ok(path)
}
fn inspect_audio(path: &Path) -> Res<Value> {
    let exe = tool("ffprobe.exe").ok_or("音声の選択には ffprobe.exe が必要です")?;
    let out = Command::new(exe)
        .creation_flags(0x08000000)
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-select_streams",
            "a",
            "-show_entries",
            "stream=index,codec_name,channels:stream_tags=title,language",
            "-of",
            "json",
            "-i",
        ])
        .arg(path)
        .output()?;
    if !out.status.success() {
        return Err("音声トラックを読み取れませんでした".into());
    }
    let info: Value = serde_json::from_slice(&out.stdout)?;
    let tracks = info["streams"].as_array().ok_or("音声情報なし")?;
    let m = path.metadata()?;
    let stamp = m
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)?
        .as_nanos();
    Ok(json!({"tracks":tracks,"stamp":format!("{}-{stamp}",m.len())}))
}
fn audio_args(q: &Value, count: usize) -> Res<Vec<String>> {
    let mut args = Vec::new();
    match q["audio"].as_str() {
        Some("mute") => args.push("-an".into()),
        Some("mix") => args.extend(["-map".into(), "0:a:0?".into()]),
        Some("all") => args.extend(["-map".into(), "0:a?".into()]),
        Some("selected" | "combine") => {
            let mut ids = std::collections::BTreeSet::new();
            for n in q["keep"].as_array().ok_or("音声を選択してください")? {
                let i = n
                    .as_u64()
                    .filter(|i| *i < count as u64)
                    .ok_or("無効なトラック")?;
                if !ids.insert(i) {
                    return Err("トラックが重複しています".into());
                }
            }
            if ids.is_empty() || ids.len() > 64 {
                return Err("音声は1〜64本を選択してください".into());
            }
            if q["audio"] == "combine" && ids.len() > 1 {
                let inputs = ids.iter().map(|i| format!("[0:a:{i}]")).collect::<String>();
                args.extend([
                    "-filter_complex".into(),
                    format!(
                        "{inputs}amix=inputs={}:duration=longest:normalize=1[mixed]",
                        ids.len()
                    ),
                    "-map".into(),
                    "[mixed]".into(),
                ]);
            } else {
                for i in ids {
                    args.extend(["-map".into(), format!("0:a:{i}")]);
                }
            }
        }
        _ => return Err("音声設定を確認してください".into()),
    }
    Ok(args)
}
#[test]
fn select_audio() {
    let mut q = json!({"audio":"selected","keep":[1,3]});
    assert_eq!(
        audio_args(&q, 4).unwrap(),
        ["-map", "0:a:1", "-map", "0:a:3"]
    );
    q["audio"] = json!("combine");
    assert!(audio_args(&q, 4).unwrap()[1].starts_with("[0:a:1][0:a:3]amix="));
    for bad in [
        json!([]),
        json!([2, 2]),
        json!([4]),
        json!([-1]),
        json!(["0"]),
    ] {
        q["keep"] = bad;
        assert!(audio_args(&q, 4).is_err());
    }
}
fn export(root: &Path, q: &Value) -> Res<Value> {
    let p = input(root, q)?;
    let a = q["a"].as_f64().ok_or("IN")?;
    let b = q["b"].as_f64().ok_or("OUT")?;
    if a < 0.0 || b <= a || b - a > 1800.0 || b > 604800.0 {
        return Err("範囲は30分以内で指定してください".into());
    }
    let exe = tool("ffmpeg.exe").ok_or("FFmpeg が必要です。README を参照してください")?;
    let count = if matches!(q["audio"].as_str(), Some("selected" | "combine")) {
        let info = inspect_audio(&p)?;
        if q["stamp"] != info["stamp"] {
            return Err("録画が更新されました。音声を選択し直してください".into());
        }
        info["tracks"].as_array().ok_or("音声情報なし")?.len()
    } else {
        0
    };
    let audio = audio_args(q, count)?;
    let dir = root.join("Clips");
    fs::create_dir_all(&dir)?;
    if !dir.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err("Clips folder".into());
    }
    let dest = dir.join(format!(
        "Cut_{}.mkv",
        chrono::Local::now().format("%Y%m%d_%H%M%S_%3f")
    ));
    let mut cmd = Command::new(exe);
    cmd.creation_flags(0x08000000)
        .args([
            "-nostdin",
            "-n",
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-ss",
            &format!("{a:.3}"),
            "-i",
        ])
        .arg(p)
        .args(["-t", &format!("{:.3}", b - a), "-map", "0:v:0"]);
    cmd.args(audio);
    cmd.args([
        "-c:v",
        "libx264",
        "-preset",
        "veryfast",
        "-threads",
        "3",
        "-crf",
        "18",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
    ])
    .arg(&dest);
    if !cmd.output()?.status.success() {
        return Err("書き出し失敗。形式・空き容量・libx264 を確認してください".into());
    }
    Ok(json!(format!(
        "Clips/{}",
        dest.file_name().unwrap().to_string_lossy()
    )))
}
pub fn handle(root: &Path, q: &Value) -> Res<Value> {
    match q["cmd"].as_str() {
        Some("audioInfo") => inspect_audio(&input(root, q)?),
        Some("export") => export(root, q),
        Some("refresh") => events::index(root, events::collect()?),
        Some("mark") => {
            events::mark()?;
            Ok(json!("マークしました"))
        }
        Some("studio" | "tracks" | "start" | "stop") => studio::handle(q),
        _ => Err("unknown".into()),
    }
}
pub fn serve(root: &Path, listener: TcpListener, key: &str) -> Res<()> {
    listener.set_nonblocking(true)?;
    let timeout = Instant::now() + Duration::from_secs(75);
    while Instant::now() < timeout {
        let Ok((tcp, _)) = listener.accept() else {
            thread::sleep(Duration::from_millis(120));
            continue;
        };
        tcp.set_nonblocking(false)?;
        tcp.set_read_timeout(Some(Duration::from_secs(4)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(10)))?;
        let Ok(mut ws) = tungstenite::accept(tcp) else {
            continue;
        };
        if !matches!(ws.read(),Ok(Message::Text(t)) if t.as_str()==key) {
            continue;
        }
        ws.get_mut()
            .set_read_timeout(Some(Duration::from_secs(3600 * 12)))?;
        ws.send(Message::Text(
            json!({"ready":true,"ffmpeg":tool("ffmpeg.exe").is_some()})
                .to_string()
                .into(),
        ))?;
        let mut auto = crate::recording::Watch::default();
        let mut job: Option<crate::highlights::Job> = None;
        while let Ok(msg) = ws.read() {
            if msg.is_close() {
                break;
            }
            if let Message::Text(t) = msg {
                if t.len() > 65536 {
                    break;
                }
                let q: Value = serde_json::from_str(&t)?;
                let result = (|| -> Res<Value> {
                    match q["cmd"].as_str() {
                        Some("rules" | "saveRules") => crate::recording::settings(&q),
                        Some("detect") => crate::recording::status(),
                        Some("watch") => auto.control(&q),
                        Some("analyze") => {
                            if job.is_some() {
                                return Err("解析中".into());
                            }
                            job = Some(crate::highlights::Job::start(
                                input(root, &q)?,
                                q["source"].as_str().ok_or("source")?,
                            )?);
                            Ok(json!(true))
                        }
                        Some("cancelAnalysis") => {
                            job = None;
                            Ok(json!(true))
                        }
                        Some("poll") => {
                            let result = job.as_ref().ok_or("job")?.poll();
                            if !matches!(result, Ok(Value::Null)) {
                                job = None
                            }
                            result
                        }
                        _ => handle(root, &q),
                    }
                })();
                let reply = match result {
                    Ok(v) => json!({"id":q["id"],"result":v}),
                    Err(e) => json!({"id":q["id"],"error":e.to_string()}),
                };
                if ws.send(Message::Text(reply.to_string().into())).is_err() {
                    break;
                }
            }
        }
        break;
    }
    Ok(())
}

#[cfg(test)]
mod bridge_tests {
    use super::*;
    #[test]
    fn input_guard() {
        let dir = std::env::temp_dir();
        for name in [
            "../a.mkv",
            "C:/a.mp4",
            "a/b/c.mp4",
            "a.txt",
            r"\\pc\movies\a.mp4",
        ] {
            assert!(input(&dir, &json!({"name":name})).is_err());
        }
    }
    #[test]
    #[ignore = "requires a disposable fixture and Playwright"]
    fn browser_fixture() {
        let root = PathBuf::from(std::env::var_os("CUE_FIXTURE").unwrap());
        assert!(root.join("fixture.ok").is_file());
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let key = format!("{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid().unwrap()
        });
        let uri = format!("{}:{}", l.local_addr().unwrap().port(), key);
        fs::write(root.join("session"), uri).unwrap();
        serve(&root, l, &key).unwrap();
    }
}
