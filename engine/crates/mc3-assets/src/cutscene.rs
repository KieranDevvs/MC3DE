//! Cutscene folders (`cutscene/<name>/`, cutscenes.md): `cast.cs` (FUN_00312718) and `events.cs` (FUN_003129B0).

use anyhow::{Result, bail};

/// One `Cast` line: `ref` / `val`, the kind (`ENTITY`, `LEVEL`) and the name.
#[derive(Clone, Debug, PartialEq)]
pub struct CastEntry {
    pub reference: bool,
    pub kind: String,
    pub name: String,
}

/// `cast.cs`: the actors, the `Data` animations (kind, name) and the bookmarks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cast {
    pub entries: Vec<CastEntry>,
    pub data: Vec<(String, String)>,
    pub bookmarks: Vec<f32>,
}

/// One `events.cs` event: `time` is None for a `Startup_Event`; `fields` are the `Key:` lines (values joined by
/// single spaces).
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub time: Option<f32>,
    pub name: String,
    pub kind: String,
    pub fields: Vec<(String, String)>,
}

impl Event {
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
    }

    /// The event's blocking query (vtable +8): `ENDSCENE` returns 1 (0x5BEBF0), so the scene parks it and runs it on
    /// the next update; every other shipped type returns 0 (0x5BEA70) and runs at once (FUN_003122B0).
    pub fn blocks(&self) -> bool {
        self.kind.eq_ignore_ascii_case("ENDSCENE")
    }
}

fn lines(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| !w.is_empty())
}

pub fn parse_cast(text: &str) -> Result<Cast> {
    let mut cast = Cast::default();
    let mut section = "";
    for w in lines(text) {
        match (section, w[0]) {
            (_, "}") => section = "",
            ("", "Version:") => {}
            ("", "Cast") => section = "cast",
            ("", "Data") => section = "data",
            ("", "Bookmarks") => section = "bookmarks",
            ("cast", r) if w.len() >= 3 => {
                cast.entries.push(CastEntry { reference: r == "ref", kind: w[1].to_string(), name: w[2].to_string() })
            }
            ("data", k) if w.len() >= 2 => cast.data.push((k.to_string(), w[1].to_string())),
            ("bookmarks", v) => cast.bookmarks.push(v.parse::<i32>()? as f32),
            _ => bail!("cast.cs: unexpected line {w:?}"),
        }
    }
    Ok(cast)
}

pub fn parse_events(text: &str) -> Result<Vec<Event>> {
    let mut events = Vec::new();
    let mut open: Option<Event> = None;
    for w in lines(text) {
        match w[0] {
            "Version:" | "Events" | "{" => {}
            "}" => {
                if let Some(e) = open.take() {
                    events.push(e);
                }
            }
            "Startup_Event" if w.len() >= 2 => {
                open = Some(Event { time: None, name: String::new(), kind: w[1].to_string(), fields: Vec::new() })
            }
            "Event" if w.len() >= 4 => {
                open = Some(Event { time: Some(w[1].parse()?), name: w[2].to_string(), kind: w[3].to_string(), fields: Vec::new() })
            }
            k if k.ends_with(':') => match &mut open {
                Some(e) => e.fields.push((k.trim_end_matches(':').to_string(), w[1..].join(" "))),
                None => bail!("events.cs: field {k} outside an event"),
            },
            _ => bail!("events.cs: unexpected line {w:?}"),
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cast_and_events() {
        let cast = parse_cast("Version: 100\nCast 1 {\n\tref ENTITY DET\n}\nData {\n\tCAMERA CSCamera\n\tANIM DET/DET\n}\nBookmarks 1 {\n\t284\n}\n").unwrap();
        assert_eq!(cast.entries, vec![CastEntry { reference: true, kind: "ENTITY".into(), name: "DET".into() }]);
        assert_eq!(cast.data[0], ("CAMERA".into(), "CSCamera".into()));
        assert_eq!(cast.bookmarks, vec![284.0]);
        let ev = parse_events(
            "Version: 101\nEvents {\n\tStartup_Event CAMERA {\n\t\tAnim: \t CSCamera\n\t}\n\n\tStartup_Event ENTITYPOS {\n\t\tPosition: \t 0.0 1.0 2.0\n\t}\n\tEvent 9.466667 SwitchCamera GENERIC {\n\t\tEventString: \t SwitchCamera\n\t}\n\tEvent 15.5 EndScene ENDSCENE {\n\n\t}\n\n}\n",
        )
        .unwrap();
        assert_eq!(ev.len(), 4);
        assert_eq!(ev[0].field("Anim"), Some("CSCamera"));
        assert_eq!(ev[1].field("Position"), Some("0.0 1.0 2.0"));
        assert_eq!(ev[2].time, Some(9.466667));
        assert!(ev[3].blocks() && !ev[2].blocks());
    }

    /// Every shipped `cast.cs` / `events.cs` parses (data present only).
    #[test]
    fn shipped_files_parse() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/cutscene");
        let Ok(dirs) = crate::fs::read_dir(&root) else { return };
        let mut n = 0;
        for d in dirs.flatten() {
            if let Ok(t) = crate::overlay::read_to_string(d.path().join("cast.cs")) {
                parse_cast(&t).unwrap_or_else(|e| panic!("{:?}: {e}", d.path()));
                n += 1;
            }
            if let Ok(t) = crate::overlay::read_to_string(d.path().join("events.cs")) {
                parse_events(&t).unwrap_or_else(|e| panic!("{:?}: {e}", d.path()));
            }
        }
        assert!(n > 0);
    }
}
