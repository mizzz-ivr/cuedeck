use crate::{audio::Audio, events, Res};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    io::ErrorKind,
    net::TcpStream,
    time::{Duration, Instant},
};
use tungstenite::{Message, WebSocket};
type Socket = WebSocket<TcpStream>;
fn send(s: &mut Socket, v: Value) -> Res<()> {
    s.send(Message::Text(v.to_string().into()))?;
    Ok(())
}
fn press(a: &Audio, action: &str) -> Res<()> {
    match action {
        "mic" => {
            a.mic(true)?;
        }
        "output" => a.switch(if a.current()? == "BUDS" {
            "QR30"
        } else {
            "BUDS"
        })?,
        "buds" => a.switch("BUDS")?,
        "qr30" => a.switch("QR30")?,
        "mark" => events::mark()?,
        "review" => {
            std::process::Command::new(std::env::current_exe()?)
                .arg("--review")
                .spawn()?;
        }
        _ => return Err("action".into()),
    }
    Ok(())
}
pub fn run(args: &[String]) -> Res<()> {
    let opt = |key: &str| {
        args.windows(2)
            .find(|a| a[0] == key)
            .map(|a| a[1].as_str())
            .ok_or("arguments")
    };
    let port = opt("-port")?.parse::<u16>()?;
    let tcp = TcpStream::connect(("127.0.0.1", port))?;
    tcp.set_read_timeout(Some(Duration::from_secs(15)))?;
    let (mut s, _) = tungstenite::client(format!("ws://127.0.0.1:{port}"), tcp)?;
    s.get_mut()
        .set_read_timeout(Some(Duration::from_millis(800)))?;
    send(
        &mut s,
        json!({"event":opt("-registerEvent")?,"uuid":opt("-pluginUUID")?}),
    )?;
    let audio = Audio::new()?;
    let mut keys: HashMap<String, (String, i32)> = HashMap::new();
    let mut watch = events::Watch::new();
    let mut last = Instant::now();
    let mut timer = Instant::now();
    let mut state = String::new();
    loop {
        let mut changed = false;
        match s.read() {
            Ok(Message::Text(t)) => {
                let v: Value = serde_json::from_str(&t)?;
                let ctx = v["context"].as_str().unwrap_or("");
                let action = v["action"]
                    .as_str()
                    .unwrap_or("")
                    .rsplit('.')
                    .next()
                    .unwrap_or("");
                match v["event"].as_str().unwrap_or("") {
                    "willAppear" => {
                        keys.insert(ctx.into(), (action.into(), -1));
                        changed = true;
                    }
                    "willDisappear" => {
                        keys.remove(ctx);
                        changed = true;
                    }
                    "keyDown" => {
                        if keys.get(ctx).is_some_and(|k| k.0 == action) {
                            let ok = press(&audio, action).is_ok();
                            if !ok || action == "mark" {
                                send(
                                    &mut s,
                                    json!({"event":if ok{"showOk"}else{"showAlert"},"context":ctx}),
                                )?
                            }
                            changed = true;
                        }
                    }
                    _ => {}
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => {}
            Err(e) => return Err(e.into()),
        }
        if timer.elapsed() >= Duration::from_secs(4) {
            let _ = watch.poll();
            timer = Instant::now();
        }
        if !changed && last.elapsed() < Duration::from_millis(750) {
            continue;
        }
        last = Instant::now();
        let out = audio.current().unwrap_or("OTHER");
        let muted = audio.mic(false).ok();
        for (ctx, (kind, old)) in keys.iter_mut() {
            let new = match kind.as_str() {
                "output" => match out {
                    "QR30" => 0,
                    "BUDS" => 1,
                    _ => 2,
                },
                "mic" => match muted {
                    Some(false) => 0,
                    Some(true) => 1,
                    _ => 2,
                },
                "buds" => (out == "BUDS") as i32,
                "qr30" => (out == "QR30") as i32,
                _ => continue,
            };
            if *old != new {
                send(
                    &mut s,
                    json!({"event":"setState","context":ctx,"payload":{"state":new}}),
                )?;
                *old = new;
            }
        }
        let mut visible: Vec<_> = keys.values().map(|(k, _)| k.as_str()).collect();
        visible.sort();
        let info = format!("connected {out} mic_muted={muted:?} keys={visible:?}");
        if state != info {
            state = info;
            let _ = std::fs::write(crate::data().join("deck.txt"), &state);
        }
    }
    Ok(())
}
