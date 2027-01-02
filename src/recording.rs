use crate::{data, home, studio, Res};
use serde_json::{json, Value};
use std::{collections::HashSet, fs, path::PathBuf, time::Duration};
use windows::core::BOOL;
use windows::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM},
    System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
    },
};

const BUILTIN: &str = "VALORANT-Win64-Shipping.exe
GenshinImpact.exe
Client-Win64-Shipping.exe
gakumas.exe
SilverPalaceClient-Win64-Shipping.exe
StarRail.exe
ZenlessZoneZero.exe
r5apex.exe
r5apex_dx12.exe
League of Legends.exe
Overwatch.exe
FortniteClient-Win64-Shipping.exe
cs2.exe
Minecraft.Windows.exe
StreetFighter6.exe
MonsterHunterWilds.exe
MonsterHunterRise.exe
Palworld-Win64-Shipping.exe
umamusume.exe
Endfield.exe
Among Us.exe
TslGame.exe
RainbowSix.exe
RocketLeague.exe
Marvel-Win64-Shipping.exe
GTA5.exe";

fn bin() -> PathBuf {
    home().join(r"VCRecorder\bin")
}
pub fn linked() -> bool {
    bin().join("cuedeck-rules-v1").is_file()
}
fn file() -> PathBuf {
    data().join("recording.json")
}
pub fn valid(name: &str) -> bool {
    name.len() <= 240
        && name.len() > 4
        && name == name.trim()
        && name.to_ascii_lowercase().ends_with(".exe")
        && !name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
}
fn validate(c: &Value, local: bool) -> Res<()> {
    let mode = c["mode"].as_str().unwrap_or("");
    if !(matches!(mode, "manual" | "game") || local && matches!(mode, "vc" | "both" | "either"))
        || c.get("enabled").is_some_and(|e| !local || !e.is_boolean())
        || !c["desktop"].is_boolean()
        || !local && c["desktop"] == true
    {
        return Err("録画条件が無効です".into());
    }
    if let Some(profiles) = c.get("profiles") {
        for (exe, p) in profiles.as_object().ok_or("profiles")? {
            if !valid(exe) {
                return Err("exe".into());
            }
            crate::quality::validate(p)?;
        }
    }
    let mut seen = HashSet::new();
    for (exe, rule) in c["rules"].as_object().ok_or("rules")? {
        if !valid(exe)
            || !seen.insert(exe.to_lowercase())
            || !(matches!(rule.as_str(), Some("inherit" | "game" | "manual" | "off"))
                || local && rule == "both")
        {
            return Err("実行ファイル名または条件が無効です".into());
        }
    }
    Ok(())
}
pub fn config() -> Res<Value> {
    let v = if file().exists() {
        serde_json::from_slice(&fs::read(file())?)?
    } else if linked() {
        json!({"mode":"vc","desktop":true,"rules":{}})
    } else {
        json!({"mode":"manual","desktop":false,"rules":{}})
    };
    validate(&v, linked())?;
    Ok(v)
}
pub fn catalog() -> Vec<String> {
    let list = if linked() {
        fs::read_to_string(bin().join("games.txt")).unwrap_or_default()
    } else {
        BUILTIN.to_owned()
    };
    list.lines()
        .filter(|n| valid(n))
        .map(String::from)
        .collect()
}
pub fn settings(q: &Value) -> Res<Value> {
    let local = linked();
    let _lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(data().join("rules.lock"))?;
    _lock.try_lock().map_err(|_| "別のウィンドウで保存中です")?;
    let c = config()?;
    if q["cmd"] == "saveRules" {
        if q["before"] != c {
            return Err("設定が更新されました。開き直してください".into());
        }
        let new = &q["config"];
        validate(new, local)?;
        let tmp = data().join("recording.tmp");
        fs::write(&tmp, serde_json::to_vec(new)?)?;
        fs::rename(tmp, file())?;
        return Ok(new.clone());
    }
    Ok(json!({"linked":local,"config":c,"games":catalog()}))
}
unsafe extern "system" fn window(w: HWND, p: LPARAM) -> BOOL {
    unsafe {
        if IsWindowVisible(w).as_bool() {
            let mut pid = 0;
            GetWindowThreadProcessId(w, Some(&mut pid));
            let ids = &mut *(p.0 as *mut Vec<u32>);
            if !ids.contains(&pid) {
                if GetForegroundWindow() == w {
                    ids.insert(0, pid)
                } else {
                    ids.push(pid)
                }
            }
        }
    }
    BOOL(1)
}
fn running() -> Res<Vec<String>> {
    let mut ids: Vec<u32> = Vec::new();
    let mut result = vec![];
    unsafe {
        EnumWindows(Some(window), LPARAM((&mut ids as *mut Vec<u32>) as isize))?;
        for pid in ids {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 1024];
                let mut size = buf.len() as u32;
                let ok = QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_WIN32,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut size,
                )
                .is_ok();
                let _ = CloseHandle(h);
                if ok {
                    let text = String::from_utf16_lossy(&buf[..size as usize]);
                    if let Some(name) = text.rsplit('\\').next().filter(|s| valid(s)) {
                        result.push(name.to_string())
                    }
                }
            }
        }
    }
    Ok(result)
}
fn decide(c: &Value, apps: Vec<String>) -> (Option<String>, String) {
    for name in apps {
        let policy = c["rules"]
            .as_object()
            .and_then(|m| m.iter().find(|(s, _)| s.eq_ignore_ascii_case(&name)))
            .and_then(|(_, v)| v.as_str());
        if policy.is_none() && !BUILTIN.lines().any(|s| s.eq_ignore_ascii_case(&name)) {
            continue;
        }
        let mode = match policy {
            Some("inherit") | None => c["mode"].as_str().unwrap_or("manual"),
            Some(s) => s,
        };
        return (Some(name), mode.to_owned());
    }
    (None, "manual".into())
}

pub fn status() -> Res<Value> {
    if linked() {
        let p = data().join("capture-state.json");
        if p.is_file()
            && p.metadata()?.modified()?.elapsed().unwrap_or_default() < Duration::from_secs(12)
        {
            return Ok(serde_json::from_slice(&fs::read(p)?)?);
        }
        return Ok(json!({"error":"VC Recorder 応答待ち"}));
    }
    let (active, policy) = decide(&config()?, running()?);
    Ok(json!({"active":active,"policy":policy}))
}

#[derive(Default)]
pub struct Session {
    lock: Option<fs::File>,
    owned: bool,
    hold: bool,
    journal: crate::history::Journal,
}
impl Session {
    pub fn tick(&mut self, q: &Value) -> Res<Value> {
        if linked() {
            return Err("VC Recorder が管理しています".into());
        }
        if q["enabled"] != true {
            self.stop()?;
            self.lock = None;
            self.hold = false;
            return Ok(json!({"armed":false}));
        }
        if self.lock.is_none() {
            let f = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(data().join("auto.lock"))?;
            f.try_lock().map_err(|_| "別の画面で自動録画中です")?;
            self.lock = Some(f);
        }
        let mut s = status()?;
        if s["policy"] != "game" {
            self.stop()?;
            self.hold = false;
        } else if !self.hold {
            let state = studio::handle(&json!({"cmd":"studio"}))?;
            if self.owned && state["record"] == "offline" {
                self.owned = false;
                let _ = crate::quality::restore();
                self.hold = true
            } else if !self.owned && state["record"] == "offline" && state["stream"] == "offline" {
                self.hold = true;
                if let Some(name) = s["active"].as_str() {
                    crate::quality::apply(name)?
                }
                if let Err(e) = studio::handle(&json!({"cmd":"start"})) {
                    let _ = crate::quality::restore();
                    return Err(e);
                }
                self.owned = true;
                self.hold = false;
            } else if !self.owned {
                self.hold = true
            }
        }
        self.journal.sample(if self.owned {
            s["active"].as_str()
        } else {
            None
        });
        s["owned"] = json!(self.owned);
        s["hold"] = json!(self.hold);
        s["armed"] = json!(true);
        Ok(s)
    }
    fn stop(&mut self) -> Res<()> {
        self.journal.sample(None);
        if self.owned {
            let state = studio::handle(&json!({"cmd":"studio"}))?;
            if state["record"] == "recording" {
                studio::handle(&json!({"cmd":"stop"}))?;
            }
            self.owned = false;
            let _ = crate::quality::restore();
        }
        Ok(())
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
#[test]
fn recording_rules() {
    let c = json!({"mode":"manual","desktop":false,"rules":{"sample.exe":"game","cs2.exe":"off"}});
    assert!(validate(&c, false).is_ok());
    assert_eq!(decide(&c, vec!["Sample.exe".into()]).1, "game");
    assert_eq!(
        decide(&c, vec!["cs2.exe".into(), "sample.exe".into()]).1,
        "off"
    );
    assert_eq!(decide(&c, vec!["other.exe".into()]).0, None);
    assert!(!valid("../game.exe"));
    assert!(!valid("foo.cmd"));
    assert!(validate(&json!({"mode":"vc","desktop":true,"rules":{}}), false).is_err())
}
#[derive(Default)]
pub struct Watch {
    worker: Option<Worker>,
    state: std::sync::Arc<std::sync::Mutex<Value>>,
}
type Worker = (
    std::sync::mpsc::Sender<()>,
    std::thread::JoinHandle<Result<(), String>>,
);
impl Watch {
    pub fn control(&mut self, q: &Value) -> Res<Value> {
        if q["enabled"] == false {
            self.shutdown()?;
            return Ok(json!({"armed":false}));
        }
        if q["enabled"] == true && self.worker.is_none() {
            if linked() {
                return Err("VC Recorder が管理しています".into());
            }
            let mut session = Session::default();
            let initial = session.tick(q)?;
            let copy = self.state.clone();
            *copy.lock().unwrap() = initial;
            let (tx, rx) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new().spawn(move || {
                while let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                    rx.recv_timeout(Duration::from_secs(2))
                {
                    let result = session
                        .tick(&json!({"enabled":true}))
                        .unwrap_or_else(|e| json!({"armed":true,"error":e.to_string()}));
                    *copy.lock().unwrap() = result;
                }
                session.stop().map_err(|e| e.to_string())
            })?;
            self.worker = Some((tx, thread));
        }
        if self.worker.is_some() {
            Ok(self.state.lock().unwrap().clone())
        } else {
            status()
        }
    }
    fn shutdown(&mut self) -> Res<()> {
        if let Some((tx, h)) = self.worker.take() {
            let _ = tx.send(());
            h.join().map_err(|_| "worker")??;
        }
        Ok(())
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
