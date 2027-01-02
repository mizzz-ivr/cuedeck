use crate::Res;
use serde_json::{json, Value};
use std::{os::windows::process::CommandExt, process::Command};
fn ver(s: &str) -> Option<[u32; 3]> {
    let parts = s
        .split('.')
        .map(|n| n.parse::<u32>().ok())
        .collect::<Option<Vec<_>>>()?;
    parts.try_into().ok()
}
pub fn check() -> Res<Value> {
    let ps = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or("Windows")?)
        .join(r"System32\WindowsPowerShell\v1.0\powershell.exe");
    let script = r#"$ErrorActionPreference='Stop';$ProgressPreference='SilentlyContinue'
$r=Invoke-RestMethod -Uri 'https://api.github.com/repos/mizzz-ivr/cuedeck/releases/latest' -TimeoutSec 12
if($r.draft -or $r.prerelease -or $r.tag_name -notmatch '^v[0-9]+\.[0-9]+\.[0-9]+$'){throw 'version'}
Write-Output $r.tag_name.Substring(1)"#;
    let result = Command::new(ps)
        .creation_flags(0x08000000)
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .output()?;
    if !result.status.success() {
        return Err("GitHub に接続できませんでした".into());
    }
    let v = String::from_utf8(result.stdout)?.trim().to_owned();
    let newer = ver(&v).ok_or("version")? > ver(env!("CARGO_PKG_VERSION")).unwrap();
    Ok(json!({"version":v,"newer":newer}))
}
#[test]
fn versions() {
    assert!(ver("0.10.0") > ver("0.9.1"));
    assert!(ver("0.1.2-rc").is_none());
    assert!(ver("1.2").is_none())
}
