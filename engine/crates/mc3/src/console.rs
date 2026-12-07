//! Debug console (E-09): backquote opens a command line drawn with the overlay font; Enter runs the line, Escape or
//! backquote closes it. While it is open, keys go to the line instead of the car. Engine tooling, not a game feature.

/// A parsed console command.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Help,
    /// Switch the city variant; `None` keeps the current value.
    Variant { city: Option<String>, time: Option<String>, weather: Option<String> },
    /// Put the car on the ground at (x, z), searching down from y; heading in degrees.
    Teleport { x: f32, y: f32, z: f32, heading: f32 },
    /// Put the car at reset point N of the city's `.reset` file.
    Reset(usize),
    MusicNext,
    MusicToggle,
    Overlay,
    /// A cheat code as typed (case kept: FUN_0034A4B0 compares exactly).
    Cheat(String),
}

pub const CITIES: &[&str] = &["atlanta", "detroit", "sd", "tokyo"];
pub const TIMES: &[&str] = &["dawn", "dusk", "midnight"];
pub const WEATHERS: &[&str] = &["clear", "cloudy", "rainy"];

pub const HELP: &str = "city <atlanta|detroit|sd|tokyo> [time] [weather]   time <dawn|dusk|midnight>   \
weather <clear|cloudy|rainy>\ntp <x> <y> <z> [heading]   reset <n>   music next|toggle   overlay   cheat <code>   help";

/// Parses one console line.
pub fn parse(line: &str) -> Result<Command, String> {
    let words: Vec<String> = line.split_whitespace().map(|w| w.to_ascii_lowercase()).collect();
    let Some(head) = words.first() else { return Err(String::new()) };
    let pick = |list: &[&str], w: Option<&String>, what: &str| -> Result<Option<String>, String> {
        match w {
            None => Ok(None),
            Some(w) if list.contains(&w.as_str()) => Ok(Some(w.clone())),
            Some(w) => Err(format!("unknown {what} {w} ({})", list.join(", "))),
        }
    };
    let num = |w: Option<&String>, what: &str| -> Result<f32, String> {
        w.ok_or(format!("missing {what}"))?.parse::<f32>().map_err(|_| format!("bad {what}")).and_then(|v| if v.is_finite() { Ok(v) } else { Err(format!("bad {what}")) })
    };
    match head.as_str() {
        "help" | "?" => Ok(Command::Help),
        "city" => {
            let city = pick(CITIES, words.get(1), "city")?.ok_or("city needs a name")?;
            Ok(Command::Variant { city: Some(city), time: pick(TIMES, words.get(2), "time")?, weather: pick(WEATHERS, words.get(3), "weather")? })
        }
        "time" => Ok(Command::Variant { city: None, time: Some(pick(TIMES, words.get(1), "time")?.ok_or("time needs a value")?), weather: None }),
        "weather" => Ok(Command::Variant { city: None, time: None, weather: Some(pick(WEATHERS, words.get(1), "weather")?.ok_or("weather needs a value")?) }),
        "tp" | "teleport" => Ok(Command::Teleport {
            x: num(words.get(1), "x")?,
            y: num(words.get(2), "y")?,
            z: num(words.get(3), "z")?,
            heading: if words.len() > 4 { num(words.get(4), "heading")? } else { 0.0 },
        }),
        "reset" => words.get(1).ok_or("reset needs a point number")?.parse::<usize>().map(Command::Reset).map_err(|_| "bad point number".into()),
        "music" => match words.get(1).map(String::as_str) {
            Some("next") => Ok(Command::MusicNext),
            Some("toggle") | None => Ok(Command::MusicToggle),
            Some(other) => Err(format!("music {other}: use next or toggle")),
        },
        "overlay" => Ok(Command::Overlay),
        "cheat" => line.split_whitespace().nth(1).map(|c| Command::Cheat(c.to_owned())).ok_or_else(|| "cheat needs a code".into()),
        other => Err(format!("unknown command {other} (help)")),
    }
}

/// The console's state: open flag, the line being typed and the last output lines.
#[derive(Default)]
pub struct Console {
    pub open: bool,
    pub line: String,
    pub output: Vec<String>,
}

impl Console {
    /// Adds a printed line, keeping the last 8.
    pub fn print(&mut self, text: impl Into<String>) {
        for l in text.into().lines() {
            self.output.push(l.to_string());
        }
        let excess = self.output.len().saturating_sub(8);
        self.output.drain(..excess);
    }

    /// Typed text (winit `KeyEvent::text`): printable characters only.
    pub fn type_text(&mut self, text: &str) {
        self.line.extend(text.chars().filter(|c| !c.is_control() && *c != '`'));
    }

    /// Takes the typed line (Enter), echoing it.
    pub fn submit(&mut self) -> String {
        let line = std::mem::take(&mut self.line);
        self.print(format!("> {line}"));
        line
    }

    /// The text to draw: output, then the prompt.
    pub fn text(&self) -> String {
        let mut t = self.output.join("\n");
        if !t.is_empty() {
            t.push('\n');
        }
        t.push_str(&format!("> {}_", self.line));
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_commands() {
        assert_eq!(parse("city SD midnight"), Ok(Command::Variant { city: Some("sd".into()), time: Some("midnight".into()), weather: None }));
        assert_eq!(parse("weather rainy"), Ok(Command::Variant { city: None, time: None, weather: Some("rainy".into()) }));
        assert_eq!(parse("tp 10 2 -30 90"), Ok(Command::Teleport { x: 10.0, y: 2.0, z: -30.0, heading: 90.0 }));
        assert_eq!(parse("reset 3"), Ok(Command::Reset(3)));
        assert_eq!(parse("music next"), Ok(Command::MusicNext));
        assert!(parse("city paris").is_err());
        assert!(parse("tp 1 2").is_err());
        assert!(parse("tp 1 nan 2").is_err());
        assert!(parse("fly").is_err());
        assert_eq!(parse("cheat Rjnr"), Ok(Command::Cheat("Rjnr".into())));
    }

    #[test]
    fn keeps_last_lines_and_filters_text() {
        let mut c = Console::default();
        for i in 0..12 {
            c.print(format!("{i}"));
        }
        assert_eq!(c.output.first().map(String::as_str), Some("4"));
        c.type_text("ab`\u{8}c");
        assert_eq!(c.line, "abc");
        assert_eq!(c.submit(), "abc");
        assert!(c.line.is_empty());
    }
}
