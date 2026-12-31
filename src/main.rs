#![windows_subsystem = "windows"]
mod audio;
mod deck;
mod events;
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
    let html = include_str!("viewer.html").replace("__DATA__", &data);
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
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(dir) = env::var_os(base) {
                let chrome = PathBuf::from(dir).join(r"Google\Chrome\Application\chrome.exe");
                if chrome.is_file()
                    && std::process::Command::new(chrome)
                        .arg(format!("--app={uri}"))
                        .spawn()
                        .is_ok()
                {
                    return Ok(());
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
fn run(args: &[String]) -> Res<()> {
    fs::create_dir_all(data())?;
    if args.iter().any(|s| s == "-port") {
        return deck::run(args);
    }
    match args.get(1).map(String::as_str) {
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
        if args.len() == 1 || args.get(1).is_some_and(|s| s == "--review") {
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
