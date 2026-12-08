//! The game's localised strings (`fonts/*.strtbl`, exported by `mc3de strings` to `<data>/strings/<table>.<lang>.json`,
//! docs/formats/strings.md), looked up by string id as FUN_002BE4C0 does on the table 0x6BE860.
//!
//! The game states load the tables into 0x6BE860 with FUN_002BE1C0(table, name, language DAT_00619AF8, set, …): the
//! state with vtable 0x623988 (enter FUN_001A9C38) `mcstrings02` as set 2, 0x6239C0 (FUN_001AA730) `mcstrings04` set
//! 4 and `mcloadstrings` set 0xFFFF, 0x623E80 (FUN_001BE2B0) `mcstrings08` set 8, 0x623EB8 (FUN_001BE628)
//! `mcstrings01` set 1 for every language slot 0..4; each picks the `_pal` file when the byte DAT_0061C4A4 is set (the
//! PAL disc). Interim (GU-60): the lookup order across sets (FUN_002BE4C0) is not traced; the English `_pal` tables
//! 01, 02, 04, 08 are merged (earlier first), then the non-PAL ones for ids the PAL ones lack.

use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
pub struct Strings {
    map: HashMap<String, String>,
}

impl Strings {
    /// The tables of language `lang` (`en`, `es`, `fr`, `de`, `it`): the game loads only its language's slot, so a
    /// missing id shows the id itself, as FUN_002BE4C0's stand-in does.
    pub fn load(dir: &Path, lang: &str) -> Strings {
        Strings::load_tables(dir, lang, &[])
    }

    /// As [`Strings::load`] with the tables `first` ahead of the usual ones: the loading screens' state loads
    /// `mcloadstrings` (set 0xFFFF) beside them. Order does not change the text: the 600 ids it shares with the other
    /// tables read the same.
    pub fn load_tables(dir: &Path, lang: &str, first: &[&str]) -> Strings {
        let mut map = HashMap::new();
        let usual = ["mcstrings01_pal", "mcstrings02_pal", "mcstrings04_pal", "mcstrings08_pal", "mcstrings01", "mcstrings02", "mcstrings04", "mcstrings08"];
        for table in first.iter().chain(usual.iter()) {
            let path = dir.join(format!("{table}.{lang}.json"));
            let Ok(bytes) = mc3_assets::overlay::read(&path) else { continue };
            let Ok(serde_json::Value::Object(o)) = serde_json::from_slice::<serde_json::Value>(&bytes) else {
                log::warn!("strings: {} is not a JSON object", path.display());
                continue;
            };
            for (k, v) in o {
                if let serde_json::Value::String(s) = v {
                    map.entry(k).or_insert(s);
                }
            }
        }
        Strings { map }
    }

    /// The string for `id`, or the id itself when the tables lack it.
    pub fn get<'a>(&'a self, id: &'a str) -> &'a str {
        self.map.get(id).map_or(id, String::as_str)
    }

    /// The string for `id` when the tables have it (FUN_002BE4C0's entry +8 non-null).
    pub fn lookup(&self, id: &str) -> Option<&str> {
        self.map.get(id).map(String::as_str)
    }
}

/// `%d` / `%i` in a game format string replaced by `n` (FUN_00435D68 with one integer).
pub fn format_int(fmt: &str, n: i32) -> String {
    if fmt.contains("%d") {
        fmt.replacen("%d", &n.to_string(), 1)
    } else {
        fmt.replacen("%i", &n.to_string(), 1)
    }
}

/// A `printf` argument.
#[derive(Clone, Debug)]
pub enum Arg<'a> {
    S(&'a str),
    D(i32),
}

/// FUN_00432778 / FUN_00435D68 for the game's format strings: `%s` and `%d` / `%i` take the next argument in turn,
/// `%%` is a percent sign; a missing argument leaves the field empty.
pub fn printf(fmt: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let mut next = args.iter();
    let mut chars = fmt.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('s') | Some('d') | Some('i') => match next.next() {
                Some(Arg::S(s)) => out.push_str(s),
                Some(Arg::D(n)) => out.push_str(&n.to_string()),
                None => {}
            },
            Some(o) => {
                out.push('%');
                out.push(o);
            }
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn printf_fills_in_turn() {
        assert_eq!(printf("$%d %s", &[Arg::D(500), Arg::S("Instead of vehicle")]), "$500 Instead of vehicle");
        assert_eq!(printf("%s (Race %d of %d) 100%%", &[Arg::S("A"), Arg::D(2), Arg::D(5)]), "A (Race 2 of 5) 100%");
    }

    #[test]
    fn format_int_fills_the_place() {
        assert_eq!(format_int("%dth Place", 4), "4th Place");
    }
}
