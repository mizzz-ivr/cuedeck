use crate::{bridge::tool, Res};
use serde_json::{json, Value};
use std::{
    io::{BufReader, Read},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc::{self, Receiver, TryRecvError},
};

use std::sync::Arc;
pub struct Job {
    rx: Receiver<Result<Value, String>>,
    _guard: Arc<()>,
}
impl Job {
    pub fn start(path: PathBuf, source: &str) -> Res<Self> {
        let mode = match source {
            "voice" => 0,
            "mix" => 1,
            "discord" => 3,
            "mic" => 4,
            _ => return Err("source".into()),
        };
        let (tx, rx) = mpsc::channel();
        let guard = Arc::new(());
        let alive = Arc::downgrade(&guard);
        std::thread::Builder::new().spawn(move || {
            let result = scan(path, mode, alive).map_err(|e| e.to_string());
            let _ = tx.send(result);
        })?;
        Ok(Self { rx, _guard: guard })
    }
    pub fn poll(&self) -> Res<Value> {
        match self.rx.try_recv() {
            Ok(v) => Ok(v?),
            Err(TryRecvError::Empty) => Ok(Value::Null),
            _ => Err("音声解析を中断しました".into()),
        }
    }
}

fn scan(path: PathBuf, mode: u8, alive: std::sync::Weak<()>) -> Res<Value> {
    let mut cmd = Command::new(tool("ffmpeg.exe").ok_or("FFmpeg が必要です")?);
    cmd.creation_flags(0x08000000 | 0x4000)
        .args([
            "-nostdin",
            "-v",
            "error",
            "-threads",
            "1",
            "-filter_complex_threads",
            "1",
            "-filter_threads",
            "1",
            "-protocol_whitelist",
            "file",
            "-format_whitelist",
            "mov,matroska,webm",
            "-i",
        ])
        .arg(path);
    if mode == 0 {
        cmd.args(["-filter_complex","[0:a:2][0:a:3]amix=inputs=2:duration=longest:normalize=0,highpass=f=140,lowpass=f=3400[voices]","-map","[voices]"]);
    } else {
        cmd.args(["-map", &format!("0:a:{}", mode - 1)]);
    }
    if mode != 0 {
        cmd.args(["-af", "highpass=f=140,lowpass=f=3400"]);
    }
    let mut child = cmd
        .args([
            "-vn", "-sn", "-dn", "-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut buf = [0u8; 4000];
    let mut levels = Vec::new();
    while reader.read_exact(&mut buf).is_ok() {
        if alive.strong_count() == 0 {
            let _ = child.kill();
            let _ = child.wait();
            return Err("cancelled".into());
        }
        let energy = buf
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| (i16::from_le_bytes([b[0], b[1]]) as f64 / 32768.).powi(2))
            .sum::<f64>()
            / 2000.;
        levels.push((10. * energy.max(1e-10).log10()) as f32);
    }
    drop(reader);
    if !child.wait()?.success() || levels.is_empty() {
        return Err("音声を取得できません。音源を全体に変更してください".into());
    }
    Ok(json!({"peaks":detect(&levels)}))
}

// Compare sustained 750 ms bursts with nearby active speech, ignoring silence.
fn detect(levels: &[f32]) -> Vec<(f32, f32)> {
    let mut found = Vec::new();
    let mut floor = -36.;
    for (i, w) in levels.windows(3).enumerate() {
        if i % 20 == 0 {
            let mut local: Vec<_> = levels[i.saturating_sub(120)..(i + 120).min(levels.len())]
                .iter()
                .copied()
                .filter(|x| *x > -48.)
                .collect();
            floor = if local.len() < 16
                || local.len() * 4 < (i + 120).min(levels.len()) - i.saturating_sub(120)
            {
                -36.
            } else {
                let mid = local.len() / 2;
                *local.select_nth_unstable_by(mid, f32::total_cmp).1
            };
        }
        let mut a = [w[0], w[1], w[2]];
        a.sort_by(f32::total_cmp);
        if a[1] < -36. || a[0] < a[1] - 16. {
            continue;
        }
        let score = a[1] - floor;
        if score >= 4. {
            found.push(((i + 1) as f32 / 4., score))
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut peaks: Vec<(f32, f32)> = Vec::new();
    for p in found {
        if peaks.iter().all(|x| (x.0 - p.0).abs() >= 15.) {
            peaks.push(p)
        }
    }
    peaks.sort_by(|a, b| a.0.total_cmp(&b.0));
    peaks
}
#[test]
fn bursts() {
    let mut v = vec![-31.; 240];
    v[5] = -4.;
    v[30..38].fill(-19.);
    v[42..50].fill(-21.);
    v[166..176].fill(-22.);
    assert_eq!(detect(&v).len(), 2);
    assert!(detect(&[-9.; 120]).is_empty());
    assert!(detect(&[-90.; 200]).is_empty());
}
