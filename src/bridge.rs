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
fn export(root: &Path, q: &Value) -> Res<Value> {
    let p = input(root, q)?;
    let a = q["a"].as_f64().ok_or("IN")?;
    let b = q["b"].as_f64().ok_or("OUT")?;
    if a < 0.0 || b <= a || b - a > 1800.0 || b > 604800.0 {
        return Err("範囲は30分以内で指定してください".into());
    }
    let exe = tool("ffmpeg.exe").ok_or("FFmpeg が必要です。README を参照してください")?;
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
    match q["audio"].as_str() {
        Some("mute") => {
            cmd.arg("-an");
        }
        Some("mix") => {
            cmd.args(["-map", "0:a:0?"]);
        }
        _ => {
            cmd.args(["-map", "0:a?"]);
        }
    }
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
