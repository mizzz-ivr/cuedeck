use crate::events::Events;
use chrono::{Local, NaiveDateTime};
use std::{
    collections::BTreeSet,
    fs,
    io::{BufRead, BufReader},
    path::Path,
};

pub fn game(name: &str) -> Option<&'static str> {
    let n = name.to_lowercase();
    for (title, aliases) in [
        ("VALORANT", "valorant|ヴァロラント"),
        ("原神", "原神|genshin"),
        ("鳴潮", "鳴潮|wuthering waves|wutheringwaves|wuwa"),
        (
            "学園アイドルマスター",
            "学マス|学園アイドルマスター|gakumas",
        ),
        ("崩壊：スターレイル", "star rail|starrail|スターレイル"),
        ("白銀の城", "白銀の城|silver palace|silverpalace"),
        ("Apex Legends", "apex legends|apexlegends|r5apex"),
        ("League of Legends", "league of legends"),
        ("Overwatch 2", "overwatch|オーバーウォッチ"),
        ("Fortnite", "fortnite|フォートナイト"),
        ("Counter-Strike 2", "counter-strike|counter strike|cs2"),
        ("Minecraft", "minecraft|マインクラフト"),
        (
            "Street Fighter 6",
            "street fighter 6|streetfighter6|ストリートファイター6",
        ),
        (
            "Monster Hunter Wilds",
            "monster hunter wilds|monsterhunterwilds|ワイルズ",
        ),
        (
            "Monster Hunter Rise",
            "monster hunter rise|monsterhunterrise|モンハンライズ",
        ),
        ("Palworld", "palworld|パルワールド"),
        ("ウマ娘", "ウマ娘|umamusume"),
        ("Endfield", "endfield|エンドフィールド"),
        ("Among Us", "among us|amongus"),
        ("PUBG", "pubg|battlegrounds"),
        ("Rainbow Six Siege", "rainbow six|rainbowsix"),
        ("Rocket League", "rocket league|rocketleague"),
        ("Marvel Rivals", "marvel rivals|marvelrivals"),
        ("Zenless Zone Zero", "zenless|ゼンレス"),
        ("GTA V", "gta5|gta v|grand theft auto v"),
    ] {
        if aliases.split('|').any(|alias| n.contains(alias)) {
            return Some(title);
        }
    }
    None
}
fn parse(line: &str) -> Option<(i64, &'static str, &str)> {
    let (_, rest) = line.split_once("[GameService:")?;
    let (title, body) = rest.split_once("] Game event {\"name\":\"")?;
    let title = game(title)?;
    let (event, _) = body.split_once('"')?;
    if !matches!(
        event,
        "kill"
            | "death"
            | "assist"
            | "headshot"
            | "match_start"
            | "match_end"
            | "dungeon_start"
            | "dungeon_end"
            | "battle_end"
            | "round_start"
            | "round_end"
            | "victory"
            | "clutch"
            | "goal"
            | "save"
            | "knockdown"
            | "spike_defused"
            | "spike_detonated"
    ) {
        return None;
    }
    let t = NaiveDateTime::parse_from_str(line.get(..23)?, "%Y-%m-%d %H:%M:%S,%3f")
        .ok()?
        .and_local_timezone(Local)
        .single()?;
    Some((t.timestamp_millis(), title, event))
}
pub fn import(dir: &Path, events: &mut Events, from: i64, to: i64) -> Vec<(i64, &'static str)> {
    let mut games = BTreeSet::new();
    let mut extra = Events::new();
    if let Ok(entries) = fs::read_dir(dir) {
        for file in entries.flatten() {
            let name = file.file_name();
            let s = name.to_string_lossy();
            if !s.starts_with("background.html.")
                || !s.ends_with(".log")
                || !file.file_type().is_ok_and(|t| t.is_file())
            {
                continue;
            }
            if let Ok(f) = fs::File::open(file.path()) {
                for line in BufReader::new(f).split(b'\n').map_while(Result::ok) {
                    if let Some((t, title, k)) = std::str::from_utf8(&line).ok().and_then(parse) {
                        if t < from || t > to {
                            continue;
                        }
                        games.insert((t, title));
                        if !events
                            .range((t - 500, String::new())..=(t + 500, "z".into()))
                            .any(|(_, e)| e == k)
                        {
                            extra.insert((t, k.to_owned()));
                        }
                    }
                }
            }
        }
    }
    events.extend(extra);
    games.into_iter().collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn logs() {
        let row="2026-01-02 12:34:56,123 (INFO) [GameService:Genshin Impact] Game event {\"name\":\"dungeon_end\"}";
        assert_eq!(parse(row).unwrap().1, "原神");
        assert_eq!(
            parse(
                &row.replace("Genshin Impact", "Honkai: Star Rail")
                    .replace("dungeon_end", "battle_end")
            )
            .unwrap()
            .2,
            "battle_end"
        );
        assert!(parse(&row.replace("dungeon_end", "kill_feed")).is_none());
        assert!(parse("garbage").is_none());
        assert_eq!(game("Wuthering Waves/clip.mp4"), Some("鳴潮"));
        assert_eq!(game("gakumas.exe"), Some("学園アイドルマスター"));
    }
}
