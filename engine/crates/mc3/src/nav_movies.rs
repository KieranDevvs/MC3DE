//! Career map movie archive (FUN_0029B0A8 and FUN_002703C8).
use crate::career_root::Career;

#[derive(Debug, PartialEq)]
pub struct Clip {
    pub name: String,
    pub category: String,
    pub texture: String,
}

fn parse(text: &str, retired: impl Fn(&str, &str) -> bool) -> Vec<Clip> {
    text.lines()
        .filter_map(|line| {
            let tokens: Vec<_> = line.split_whitespace().collect();
            let (name, category, texture, conditions) = match tokens.as_slice() {
                ["FileEntryTex", name, category, _, _, texture] => {
                    (*name, *category, *texture, &tokens[3..5])
                }
                [
                    "FileEntryTexComplex",
                    name,
                    category,
                    texture,
                    count,
                    rest @ ..,
                ] if count.parse::<usize>().ok()?.checked_mul(2)? == rest.len() => {
                    (*name, *category, *texture, rest)
                }
                _ => return None,
            };
            if ![name, category, texture]
                .iter()
                .all(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
            {
                return None;
            }
            conditions
                .chunks_exact(2)
                .any(|pair| pair == ["default", "default"] || retired(pair[0], pair[1]))
                .then(|| Clip {
                    name: name.into(),
                    category: category.into(),
                    texture: texture.into(),
                })
        })
        .collect()
}

pub fn available(c: &Career, tune: &str) -> Vec<Clip> {
    let path = std::path::Path::new(tune).join("ps2movies.txt");
    let Ok(text) = mc3_assets::overlay::read_to_string(path) else {
        return Vec::new();
    };
    parse(&text, |kind, task| {
        c.t.task_types.iter().any(|k| k.eq_ignore_ascii_case(kind))
            && c.t.task_retired(&c.kb.p, kind, task)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_keeps_source_order_and_accepts_any_completed_condition() {
        let text = "FileEntryTex First Tutorial default default a
            FileEntryTex Locked Story Movie Missing b
            FileEntryTexComplex Combo Tutorial c 2 Movie Missing Movie Done
            FileEntryTex Prize Reward Tournament Win d
            FileEntryTexComplex Short Story e 2 Movie Done
            FileEntryTex ../bad Story default default x";
        let list = parse(text, |k, n| {
            matches!((k, n), ("Movie", "Done") | ("Tournament", "Win"))
        });
        assert_eq!(
            list.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            ["First", "Combo", "Prize"]
        );
        assert_eq!(list[1].texture, "c");
        assert_eq!(parse(text, |_, _| false).len(), 1);
    }

    #[test]
    fn pal_archive() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../out/assets/tune/ps2movies.txt");
        let Ok(text) = mc3_assets::fs::read_to_string(path) else {
            return;
        };
        assert_eq!(parse(&text, |_, _| true).len(), 76);
        assert_eq!(parse(&text, |_, _| false).len(), 8);
    }
}
