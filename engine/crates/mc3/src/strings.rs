//! The game's localised strings (`fonts/*.strtbl`, exported by `mc3de strings` to `<data>/strings/<table>.<lang>.json`,
//! docs/formats/strings.md), looked up by string id as FUN_002BE4C0 does on the table 0x6BE860.
//!
//! Interim (GU-60): which tables 0x6BE860 holds is not traced; the English `_pal` tables 01, 02, 04, 08 are merged
//! (earlier tables first), then the non-PAL ones for ids the PAL ones lack.

use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
pub struct Strings {
    map: HashMap<String, String>,
}

impl Strings {
    pub fn load(dir: &Path) -> Strings {
        let mut map = HashMap::new();
        for table in ["mcstrings01_pal", "mcstrings02_pal", "mcstrings04_pal", "mcstrings08_pal", "mcstrings01", "mcstrings02", "mcstrings04", "mcstrings08"] {
            let path = dir.join(format!("{table}.en.json"));
            let Ok(bytes) = std::fs::read(&path) else { continue };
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
}

/// `%d` / `%i` in a game format string replaced by `n` (FUN_00435D68 with one integer).
pub fn format_int(fmt: &str, n: i32) -> String {
    if fmt.contains("%d") {
        fmt.replacen("%d", &n.to_string(), 1)
    } else {
        fmt.replacen("%i", &n.to_string(), 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_int_fills_the_place() {
        assert_eq!(format_int("%dth Place", 4), "4th Place");
    }
}
