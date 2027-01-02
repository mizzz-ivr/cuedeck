#![windows_subsystem = "windows"]
mod audio;
mod bridge;
mod deck;
mod events;
mod games;
mod highlights;
mod history;
mod picker;
mod quality;
mod recording;
mod studio;
mod update;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
use windows::{
    core::HSTRING,
    Win32::{UI::Shell::ShellExecuteW, UI::WindowsAndMessaging::*},
};
type Res<T> = Result<T, Box<dyn std::error::Error>>;
fn home() -> PathBuf {
    PathBuf::from(env::var_os("LOCALAPPDATA").unwrap_or_default())
}
fn data() -> PathBuf {
    home().join("CueDeck")
}
fn folder() -> Res<PathBuf> {
    let p = if let Ok(text) = fs::read_to_string(data().join("folder.txt")) {
        PathBuf::from(text.trim().trim_start_matches('\u{feff}'))
    } else {
        PathBuf::from(env::var_os("USERPROFILE").ok_or("profile")?).join("Videos")
    };
    if !p.is_absolute() || p.to_string_lossy().starts_with(r"\\") || !p.is_dir() {
        return Err(
            "録画フォルダーがありません。%LOCALAPPDATA%\\CueDeck\\folder.txt を確認してください。"
                .into(),
        );
    }
    Ok(p)
}
fn review(root: &Path, open: bool) -> Res<()> {
    let index = events::index(root, events::collect()?)?;
    let data = index
        .to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026");
    let html = include_str!("viewer.html")
        .replace("__EDITOR_STYLE__", include_str!("editor.css"))
        .replace(
            "__APP__",
            concat!(include_str!("viewer.js"), "\n", include_str!("editor.js")),
        )
        .replace("__DATA__", &data);
    let target = root.join("CueDeck.timeline.html");
    if target.exists()
        && !fs::read_to_string(&target)?.starts_with("<!doctype html><!-- CueDeck -->")
    {
        return Err("既存の同名ファイルを保護しました".into());
    }
    fs::write(&target, html)?;
    if open {
        // Chromium handles the local H.264/AAC Matroska recordings and app windows.
        let mut uri = String::from("file:///");
        for b in target.to_string_lossy().replace('\\', "/").bytes() {
            if b.is_ascii_alphanumeric() || b"/:._-".contains(&b) {
                uri.push(b as char)
            } else {
                uri.push_str(&format!("%{b:02X}"))
            }
        }
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        let key = format!("{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid()?
        });
        uri.push_str(&format!("#{}:{}", listener.local_addr()?.port(), key));
        for browser in [
            r"Google\Chrome\Application\chrome.exe",
            r"Microsoft\Edge\Application\msedge.exe",
        ] {
            for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
                if let Some(dir) = env::var_os(base) {
                    let chrome = PathBuf::from(dir).join(browser);
                    if chrome.is_file()
                        && std::process::Command::new(chrome)
                            .arg(format!("--app={uri}"))
                            .spawn()
                            .is_ok()
                    {
                        return bridge::serve(root, listener, &key);
                    }
                }
            }
        }
        unsafe {
            if ShellExecuteW(
                None,
                &HSTRING::from("open"),
                &HSTRING::from(target.as_os_str()),
                None,
                None,
                SW_SHOWNORMAL,
            )
            .0 as isize
                <= 32
            {
                return Err("ブラウザーで開けません".into());
            }
        }
    }
    Ok(())
}
fn initialize(config: &Path, dir: &Path) -> Res<()> {
    use std::io::Write;
    if config.exists() {
        return Ok(());
    }
    if !dir.is_absolute() || dir.to_string_lossy().starts_with(r"\\") || !dir.is_dir() {
        return Err("録画フォルダーを確認してください".into());
    }
    let staging = config.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&staging)?;
    let result = (|| -> Res<()> {
        f.write_all(dir.to_str().ok_or("Unicode path required")?.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::hard_link(&staging, config)?;
        Ok(())
    })();
    let _ = fs::remove_file(staging);
    result
}
#[test]
fn setup_preserves_config() {
    let d = std::env::temp_dir().join(format!("cue-setup-{}", std::process::id()));
    std::fs::create_dir(&d).unwrap();
    let config = d.join("folder.txt");
    assert!(initialize(&config, Path::new("relative")).is_err());
    initialize(&config, &d).unwrap();
    initialize(&config, d.parent().unwrap()).unwrap();
    assert_eq!(fs::read_to_string(&config).unwrap(), d.to_str().unwrap());
    fs::remove_file(config).unwrap();
    fs::remove_dir(d).unwrap();
}
fn run(args: &[String]) -> Res<()> {
    fs::create_dir_all(data())?;
    if args.get(1).is_some_and(|s| s == "--setup-folder") {
        return initialize(
            &data().join("folder.txt"),
            Path::new(args.get(2).ok_or("folder")?),
        );
    }
    if args.get(1).is_some_and(|s| s == "--check-ffmpeg") {
        return bridge::tool("ffmpeg.exe")
            .map(|_| ())
            .ok_or("FFmpeg".into());
    }
    if args.get(1).is_some_and(|s| s == "--folder")
        || (args.len() == 1 && (!data().join("folder.txt").is_file() || folder().is_err()))
    {
        if let Some(p) = picker::choose()? {
            return run(&[args[0].clone(), p.to_string_lossy().to_string()]);
        }
        return Ok(());
    }
    if args.iter().any(|s| s == "-port") {
        return deck::run(args);
    }
    if let Some(path) = args.get(1).map(PathBuf::from).filter(|p| p.is_dir()) {
        if !path.is_absolute() || path.to_string_lossy().starts_with(r"\\") {
            return Err("ローカルフォルダーを選択してください".into());
        }
        let config = data().join("folder.txt");
        let old = fs::read(&config).ok();
        fs::write(&config, path.to_str().ok_or("Unicode path required")?)?;
        if let Err(e) = review(&path, true) {
            if let Some(b) = old {
                fs::write(config, b)?
            } else {
                fs::remove_file(config)?
            }
            return Err(e);
        }
        return Ok(());
    }
    match args.get(1).map(String::as_str) {
        Some("--quality-apply") => quality::apply(args.get(2).ok_or("game")?)?,
        Some("--quality-restore") => quality::restore()?,
        Some("--studio-check") => {
            let v = studio::handle(&serde_json::json!({"cmd":"studio"}))?;
            fs::write(
                data().join("studio-check.txt"),
                format!(
                    "{} sources={}",
                    v["record"],
                    v["sources"].as_array().unwrap().len()
                ),
            )?;
        }
        Some("--diagnose") => {
            let a = audio::Audio::new()?;
            let mut counts = BTreeMap::new();
            for (_, name) in events::collect()? {
                *counts.entry(name).or_insert(0usize) += 1
            }
            fs::write(
                data().join("diagnose.txt"),
                format!("{}\n{:?}", a.report()?, counts),
            )?;
        }
        Some("--index") => review(&folder()?, false)?,
        Some("--mark") => events::mark()?,
        Some("--mic") => {
            audio::Audio::new()?.mic(true)?;
        }
        Some("--qr30") => audio::Audio::new()?.switch("QR30")?,
        Some("--buds") => audio::Audio::new()?.switch("BUDS")?,
        Some("--review") | None => review(&folder()?, true)?,
        _ => return Err("unknown option".into()),
    }
    Ok(())
}
fn main() {
    let args: Vec<_> = env::args().collect();
    if let Err(err) = run(&args) {
        if args.len() == 1
            || args.get(1).is_some_and(|s| Path::new(s).is_dir())
            || args
                .get(1)
                .is_some_and(|s| s == "--review" || s == "--folder")
        {
            unsafe {
                MessageBoxW(
                    None,
                    &HSTRING::from(err.to_string()),
                    &HSTRING::from("CueDeck"),
                    MB_ICONWARNING,
                );
            }
        } else if args.iter().any(|s| s == "-port") {
            let _ = fs::write(data().join("deck.txt"), "disconnected");
        }
        std::process::exit(1)
    }
}
