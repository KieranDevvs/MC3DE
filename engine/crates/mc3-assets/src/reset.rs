//! Reset points: `tune/city/<city>.reset` (FUN_003D59E0, stored at world +0x784 / names +0x788 / count +0x78C).
//!
//! A count, then per point `x y z heading name` (heading in degrees; values above 360 are reduced by 360 until
//! they are at most 360, then converted to radians). Point 0 (`Garage`) is where the player's car is placed when
//! the world starts (FUN_003D2CF0 → FUN_003DC558); without a file the game uses one point at the origin.

use glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub struct ResetPoint {
    pub position: Vec3,
    /// Radians, rotation about +y (FUN_00244F20 convention: x' = z sin + x cos, z' = z cos - x sin).
    pub heading: f32,
    pub name: String,
}

pub fn parse(text: &str) -> Vec<ResetPoint> {
    let mut w = text.split_whitespace();
    let n: usize = w.next().and_then(|t| t.parse().ok()).unwrap_or(0);
    let mut out = Vec::new();
    for _ in 0..n {
        let mut f = || w.next().and_then(|t| t.parse::<f32>().ok());
        let (Some(x), Some(y), Some(z), Some(mut h)) = (f(), f(), f(), f()) else { break };
        let name = w.next().unwrap_or_default().chars().take(31).collect();
        while h > 360.0 {
            h -= 360.0;
        }
        out.push(ResetPoint { position: Vec3::new(x, y, z), heading: h * 0.017453292, name });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_points() {
        let p = parse("2\n-152.3 0.2 88.0 270 Garage\n0 0 0 0 Origin\n");
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].name, "Garage");
        assert_eq!(p[0].position, Vec3::new(-152.3, 0.2, 88.0));
        assert!((p[0].heading - 270f32.to_radians()).abs() < 1e-5);
        assert!((parse("1 0 0 0 725 A")[0].heading - 5f32.to_radians()).abs() < 1e-5);
    }
}
