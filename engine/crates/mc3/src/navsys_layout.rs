//! Career-map title layout (FUN_0026E3A0, FUN_002A15D0). Unlike brace-delimited tunes,
//! the title's item/end_item tree has repeated keys and ordered siblings.
#[cfg(test)]
use mc3_assets::fs::OnDisk as _;
use anyhow::{Context, Result, ensure};
use std::path::Path;

#[derive(Debug)]
pub struct Tile {
    pub image: String,
    pub position: [f32; 2],
    pub size: [f32; 2],
    pub uv_pos: [f32; 2],
    pub uv_size: [f32; 2],
    pub color: [f32; 4],
}

pub fn load(tune_dir: &Path, lang: &str) -> Result<Vec<Tile>> {
    let path = tune_dir.join(format!("navtitleps2_{lang}.txt"));
    parse(&mc3_assets::overlay::read_to_string(&path)?).with_context(|| path.display().to_string())
}

fn numbers<const N: usize>(values: &[&str]) -> Result<[f32; N]> {
    ensure!(values.len() == N, "expected {N} layout components");
    let mut out = [0.0f32; N];
    for (v, token) in out.iter_mut().zip(values) {
        *v = token.parse()?;
        ensure!(v.is_finite(), "non-finite layout component");
    }
    Ok(out)
}

fn parse(text: &str) -> Result<Vec<Tile>> {
    let mut stack: Vec<(Tile, bool)> = Vec::new();
    let mut tiles = Vec::new();
    for line in text.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["item"] => stack.push((
                Tile {
                    image: String::new(),
                    position: [0.; 2],
                    size: [1.; 2],
                    uv_pos: [0.; 2],
                    uv_size: [1.; 2],
                    color: [1.; 4],
                },
                false,
            )),
            ["end_item"] => {
                let (mut tile, renderable) = stack.pop().context("unmatched end_item")?;
                if !renderable {
                    continue;
                }
                ensure!(!tile.image.is_empty(), "renderable title item missing image");
                // FUN_0029DE90 composes local layout and colour recursively. The parent
                // owns the title opacity. UVs are local to each separate texture.
                for (parent, _) in stack.iter().rev() {
                    for i in 0..2 {
                        tile.position[i] = parent.position[i] + tile.position[i] * parent.size[i];
                        tile.size[i] *= parent.size[i];
                    }
                    for i in 0..4 {
                        tile.color[i] *= parent.color[i];
                    }
                }
                tiles.push(tile);
            }
            fields => {
                let Some((tile, renderable)) = stack.last_mut() else { continue };
                match fields {
                    ["position", v @ ..] => tile.position = numbers(v)?,
                    ["size", v @ ..] => tile.size = numbers(v)?,
                    ["uv_pos", v @ ..] => tile.uv_pos = numbers(v)?,
                    ["uv_size", v @ ..] => tile.uv_size = numbers(v)?,
                    ["color", v @ ..] => tile.color = numbers(v)?,
                    ["image", image] => tile.image = (*image).to_owned(),
                    ["flags", _, flags @ ..] => *renderable = flags.contains(&"RENDERABLE"),
                    _ => {}
                }
            }
        }
    }
    ensure!(stack.is_empty(), "unterminated title item");
    ensure!(!tiles.is_empty(), "no renderable title items");
    Ok(tiles)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_transform_and_opacity_leave_uvs_alone() {
        let tiles = parse("item\nposition 0.25 0.5\nsize 0.5 0.25\ncolor 1 1 1 0.5\nitem\nposition 0.5 0\nsize 0.25 1\nuv_pos 0.1 0\ncolor 1 1 1 0.5\nflags 1 RENDERABLE\nimage test\nend_item\nend_item").unwrap();
        assert_eq!(tiles[0].position, [0.5, 0.5]);
        assert_eq!(tiles[0].size, [0.125, 0.25]);
        assert_eq!(tiles[0].uv_pos, [0.1, 0.]);
        assert_eq!(tiles[0].color[3], 0.25);
    }

    #[test]
    fn rejects_invalid_layouts() {
        for text in ["end_item", "item\nsize NaN 1", "item\nflags 1 RENDERABLE\nend_item", "item\nsize 1"] {
            assert!(parse(text).is_err());
        }
    }

    #[test]
    fn localized_titles_have_four_ordered_textures() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../out/assets/tune");
        for lang in ["de", "en", "es", "fr", "it", "jp"] {
            if !dir.join(format!("navtitleps2_{lang}.txt")).file_on_disk() {
                continue;
            }
            let tiles = load(&dir, lang).unwrap();
            assert_eq!(tiles.len(), 4);
            for (i, t) in tiles.iter().enumerate() {
                assert_eq!(t.image, format!("navsys_title0{}_{lang}", i + 1));
                if i > 0 {
                    assert!(t.position[0] > tiles[i - 1].position[0]);
                }
            }
        }
    }
}
