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
fn waveform(root: &Path, q: &Value) -> Res<Value> {
    let path = input(root, q)?;
    let stream = q["track"].as_u64().filter(|n| *n < 32).ok_or("音声番号")?;
    let start = q["start"]
        .as_f64()
        .filter(|x| (0.0..=604800.0).contains(x))
        .ok_or("開始位置")?;
    let len = q["length"]
        .as_f64()
        .filter(|x| *x > 0.0 && *x <= 180.01)
        .ok_or("波形範囲")?;
    let output = Command::new(tool("ffmpeg.exe").ok_or("FFmpeg が必要です")?)
        .creation_flags(0x08000000)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "1",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-ss",
            &format!("{start:.4}"),
            "-i",
        ])
        .arg(path)
        .args([
            "-t",
            &format!("{len:.4}"),
            "-map",
            &format!("0:a:{stream}"),
            "-vn",
            "-ac",
            "1",
            "-ar",
            "16000",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .output()?;
    if !output.status.success() {
        return Err("音声波形を読み込めません".into());
    }
    let mut peaks = vec![0u16; 1600];
    for (i, b) in output.stdout.as_chunks::<2>().0.iter().enumerate() {
        let slot = (i as f64 / (len * 10.0)) as usize;
        if slot >= peaks.len() {
            break;
        }
        peaks[slot] = peaks[slot].max(i16::from_le_bytes([b[0], b[1]]).unsigned_abs());
    }
    Ok(json!(peaks))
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
            "stream=index,codec_name,channels:stream_tags=title,language:format=duration",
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
    Ok(
        json!({"duration":info["format"]["duration"],"tracks":tracks,"stamp":format!("{}-{stamp}",m.len())}),
    )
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
            if q.get("gain").is_some() || q.get("silence").is_some() {
                let mut filters = vec![];
                let mut maps = vec![];
                for id in &ids {
                    filters.push(format!("[0:a:{id}]{}[t{id}]", volume(q, *id)?));
                    maps.push(format!("[t{id}]"))
                }
                if q["audio"] == "combine" && ids.len() > 1 {
                    filters.push(format!(
                        "{}amix=inputs={}:normalize=1[mixed]",
                        maps.concat(),
                        ids.len()
                    ));
                    maps = vec!["[mixed]".to_string()];
                }
                args.extend(["-filter_complex".into(), filters.join(";")]);
                for m in maps {
                    args.extend(["-map".into(), m])
                }
            } else if q["audio"] == "combine" && ids.len() > 1 {
                let inputs = ids.iter().map(|i| format!("[0:a:{i}]")).collect::<String>();
                args.extend([
                    "-filter_complex".into(),
                    format!("{inputs}amix=inputs={}:normalize=1[mixed]", ids.len()),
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
fn volume(q: &Value, i: u64) -> Res<String> {
    let gain = q["gain"]
        .get(i.to_string())
        .map_or(Some(100), Value::as_u64)
        .filter(|x| *x <= 200)
        .ok_or("音量は0〜200%")?;
    let mut f = format!("volume={:.2}", gain as f64 / 100.);
    if let Some(ranges) = q["silence"].as_array() {
        if ranges.len() > 32 {
            return Err("ミュートは32区間まで".into());
        }
        for m in ranges {
            if m["id"].as_u64() != Some(i) {
                continue;
            }
            let start = q["a"].as_f64().ok_or("IN")?;
            let a = (m["a"].as_f64().ok_or("mute")? - start).max(0.);
            let b = m["b"].as_f64().ok_or("mute")? - start;
            if b > a {
                f.push_str(&format!(",volume=0:enable='between(t,{a:.4},{b:.4})'"))
            }
        }
    }
    Ok(f)
}
fn visual_layers(q: &Value, k: usize) -> Res<String> {
    let mut chain = format!("[{k}:v:0]setpts=PTS-STARTPTS");
    if q["effects"].is_null() {
        return Ok(chain);
    }
    let layers = q["effects"]
        .as_array()
        .filter(|v| v.len() <= 12)
        .ok_or("映像効果は12個まで")?;
    let start = q["a"].as_f64().ok_or("IN")?;
    for (j, e) in layers.iter().enumerate() {
        let number = |field: &str| e[field].as_f64().ok_or("効果の位置・時間が不正です");
        let (x, y, w, h) = (number("x")?, number("y")?, number("w")?, number("h")?);
        let (a, b) = (number("a")? - start, number("b")? - start);
        if x < 0.
            || y < 0.
            || w < 0.01
            || h < 0.01
            || x + w > 1.000001
            || y + h > 1.000001
            || b <= a
            || a.abs() > 604800.
            || b.abs() > 604800.
        {
            return Err("効果の範囲が不正です".into());
        }
        if b <= 0. || number("a")? >= q["b"].as_f64().ok_or("OUT")? {
            continue;
        }
        let on = format!("enable='between(t,{a:.6},{b:.6})'");
        let tag = format!("l{k}_{j}");
        match e["kind"].as_str(){
 Some("mosaic")=>chain.push_str(&format!(",split[base{tag}][src{tag}];[src{tag}]crop=w=ceil(iw*{w:.8}/2)*2:h=ceil(ih*{h:.8}/2)*2:x=iw*{x:.8}:y=ih*{y:.8},pixelize=width=24:height=24[px{tag}];[base{tag}][px{tag}]overlay=x=main_w*{x:.8}:y=main_h*{y:.8}:{on}")),
 Some(t @ ("GG"|"WOW"|"NICE"|"!"))=>{
 let scale=w/(t.len() as f64+0.5);
 chain.push_str(&format!(r",drawbox=x=iw*{x:.8}:y=ih*{y:.8}:w=iw*{w:.8}:h=ih*{h:.8}:color=0x61efbf:t=fill:{on},drawtext=fontfile='C\:/Windows/Fonts/arialbd.ttf':text={t}:fontcolor=0x101822:fontsize='min(h*{h:.8}*0.75,w*{scale:.8})':x=w*{:.8}-tw/2:y=h*{:.8}-th/2:{on}",x+w/2.,y+h/2.))
 },
 _=>return Err("未対応のステッカー".into())
 }
    }
    Ok(chain)
}
#[test]
fn checked_layers() {
    let mut q =
        json!({"a":5,"b":10,"effects":[{"kind":"mosaic","x":0,"y":0,"w":0.4,"h":0.4,"a":6,"b":8}]});
    assert!(visual_layers(&q, 1)
        .unwrap()
        .contains("between(t,1.000000,3.000000)"));
    q["effects"][0]["kind"] = json!("GG;movie=");
    assert!(visual_layers(&q, 1).is_err());
    q["effects"][0]["kind"] = json!("GG");
    q["effects"][0]["x"] = json!(0.9);
    assert!(visual_layers(&q, 1).is_err());
}
fn montage(root: &Path, q: &Value) -> Res<Value> {
    let parts = q["parts"]
        .as_array()
        .filter(|p| !p.is_empty() && p.len() <= 24)
        .ok_or("1〜24区間を指定してください")?;
    let mut cmd = Command::new(tool("ffmpeg.exe").ok_or("FFmpeg が必要です")?);
    cmd.creation_flags(0x08000000).args([
        "-nostdin",
        "-n",
        "-v",
        "error",
        "-filter_complex_threads",
        "2",
    ]);
    let (mut graph, mut links, mut sum) = (String::new(), String::new(), 0.);
    for (k, r) in parts.iter().enumerate() {
        let file = input(root, r)?;
        let meta = inspect_audio(&file)?;
        let count = meta["tracks"].as_array().ok_or("tracks")?.len();
        let a = r["a"].as_f64().ok_or("IN")?;
        let len = r["b"].as_f64().ok_or("OUT")? - a;
        sum += len;
        if a < 0. || !(0.1..=1800.).contains(&len) || sum > 1800. {
            return Err("合計30分以内で指定してください".into());
        }
        cmd.args([
            "-threads",
            "1",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-ss",
            &format!("{a:.4}"),
            "-t",
            &format!("{len:.4}"),
            "-i",
        ])
        .arg(file);
        let layers = visual_layers(r, k)?;
        graph+=&format!("{layers},scale=1920:1080:force_original_aspect_ratio=decrease,pad=1920:1080:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=30,format=yuv420p[v{k}];");
        let ids = match r["audio"].as_str() {
            Some("mute") => vec![],
            Some("all" | "mix") => {
                if count == 0 {
                    vec![]
                } else {
                    vec![0]
                }
            }
            Some("selected" | "combine") => {
                if r["stamp"] != meta["stamp"] {
                    return Err("録画が更新されました。選択し直してください".into());
                }
                audio_args(r, count)?;
                r["keep"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_u64().unwrap())
                    .collect()
            }
            _ => return Err("音声の設定を確認してください".into()),
        };
        let mut inputs = String::new();
        for i in &ids {
            graph+=&format!("[{k}:a:{i}]asetpts=PTS-STARTPTS,{},aresample=48000,aformat=channel_layouts=stereo[s{k}_{i}];",volume(r,*i)?);
            inputs += &format!("[s{k}_{i}]");
        }
        if ids.is_empty() {
            graph += "anullsrc=r=48000:cl=stereo,";
        } else {
            graph += &format!("{inputs}amix=inputs={}:normalize=1,apad,", ids.len());
        }
        graph += &format!("atrim=duration={len:.4}[a{k}];");
        links += &format!("[v{k}][a{k}]");
    }
    graph += &format!("{links}concat=n={}:v=1:a=1[outv][outa]", parts.len());
    let dir = root.join("Clips");
    fs::create_dir_all(&dir)?;
    if !dir.canonicalize()?.starts_with(root.canonicalize()?) {
        return Err("Clips folder".into());
    }
    let name = format!(
        "Highlights_{}.mp4",
        chrono::Local::now().format("%Y%m%d_%H%M%S_%3f")
    );
    cmd.args([
        "-filter_complex",
        &graph,
        "-map",
        "[outv]",
        "-map",
        "[outa]",
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
        "-c:v",
        "libx264",
        "-crf",
        "18",
        "-preset",
        "veryfast",
        "-threads",
        "3",
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
    ])
    .arg(dir.join(&name));
    if !cmd.output()?.status.success() {
        return Err("結合できませんでした。動画の形式と空き容量を確認してください".into());
    }
    Ok(json!(format!("Clips/{name}")))
}

fn recycle(root: &Path, q: &Value) -> Res<Value> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use windows::{
        core::HSTRING,
        Win32::{
            System::Com::*,
            UI::{Shell::*, WindowsAndMessaging::*},
        },
    };
    let p = input(root, q)?;
    let clips = root.join("Clips");
    let clip = q["direct"] == true
        && p.parent() == Some(clips.as_path())
        && clips.symlink_metadata()?.file_attributes() & 0x400 == 0;
    if (!clip && p.parent() != Some(root))
        || !root.is_absolute()
        || p.symlink_metadata()?.file_attributes() & 0x400 != 0
        || p.file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("VCPart_")
    {
        return Err("録画直下または Clips の通常動画のみ整理できます".into());
    }
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(5)
        .open(&p)
        .map_err(|_| "使用中の録画です")?;
    let m = lock.metadata()?;
    let modified = m.modified()?;
    if (q["direct"] != true && modified.elapsed()?.as_secs() < 3600)
        || q["size"] != m.len()
        || q["end"] != modified.duration_since(std::time::UNIX_EPOCH)?.as_millis() as u64
    {
        return Err("更新直後または変更された録画は移動できません".into());
    }
    unsafe {
        let msg=HSTRING::from(format!("次の録画をごみ箱へ移動しますか？\n{}\n\nWindows で完全削除を求められた場合はキャンセルしてください。",p.display()));
        if MessageBoxW(
            None,
            &msg,
            &HSTRING::from("CueDeck ・録画の整理"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) != IDYES
        {
            return Err("キャンセルしました".into());
        }
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let res = (|| -> Res<Value> {
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
            op.SetOperationFlags(FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_WANTNUKEWARNING)?;
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(p.as_os_str()), None)?;
            op.DeleteItem(&item, None)?;
            op.PerformOperations()?;
            if op.GetAnyOperationsAborted()?.as_bool() || p.exists() {
                return Err("移動は完了していません".into());
            }
            Ok(json!(true))
        })();
        CoUninitialize();
        res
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
        .args([
            "-t",
            &format!("{:.3}", b - a),
            "-filter_complex",
            &format!("{}[edited]", visual_layers(q, 0)?),
            "-map",
            "[edited]",
        ]);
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
        Some("waveform") => waveform(root, q),
        Some("audioInfo") => inspect_audio(&input(root, q)?),
        Some("montage") => montage(root, q),
        Some("checkUpdates") => crate::update::check(),
        Some("recycle") => recycle(root, q),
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
            json!({"version":env!("CARGO_PKG_VERSION"),"ready":true,"ffmpeg":tool("ffmpeg.exe").is_some()})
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
