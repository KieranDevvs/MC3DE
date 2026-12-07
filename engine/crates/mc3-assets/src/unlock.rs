//! `tune/progress/unlockingrules.csv` (FUN_004D3FC8 → FUN_004D7158; progress.md "`unlockingrules.csv`"): the rows
//! as the CSV reader hands them over, before the unlocker converts the names to ids (`mc3::career`).

/// Lines the loader skips (FUN_004D3FC8 passes 23): the file's comment block.
pub const SKIPPED_LINES: usize = 23;
/// Rows read at most (512, 0x200).
pub const MAX_ROWS: usize = 512;
/// Conditions per row at most (10).
pub const MAX_CONDITIONS: usize = 10;

/// One row: the reward (column 0 type, column 1 id) and its conditions (column pairs 2/3, 4/5, …), all as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub reward_type: String,
    pub reward_id: String,
    /// Counted up to the first empty type cell, at most `MAX_CONDITIONS`; an empty id cell is kept as "".
    pub conditions: Vec<(String, String)>,
}

/// FUN_004D7158: after the skipped lines, at most `MAX_ROWS` rows; a row with an empty reward type or id is dropped.
/// The text is the file's bytes as Latin-1 (its comments hold 0x85 / 0x96 bytes); data rows have no quotes.
pub fn parse(text: &str) -> Vec<Row> {
    let mut out = Vec::new();
    for line in text.split('\n').skip(SKIPPED_LINES).take(MAX_ROWS) {
        let cells: Vec<&str> = line.trim_end_matches('\r').split(',').collect();
        let cell = |i: usize| cells.get(i).copied().unwrap_or("");
        if cell(0).is_empty() || cell(1).is_empty() {
            continue;
        }
        let mut conditions = Vec::new();
        while conditions.len() < MAX_CONDITIONS && !cell(2 + 2 * conditions.len()).is_empty() {
            let i = 2 + 2 * conditions.len();
            conditions.push((cell(i).to_string(), cell(i + 1).to_string()));
        }
        out.push(Row { reward_type: cell(0).to_string(), reward_id: cell(1).to_string(), conditions });
    }
    out
}

/// The file's bytes as text (Latin-1, one char per byte).
pub fn decode(bytes: &[u8]) -> String {
    bytes.iter().map(|&b| b as char).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn rows_follow_the_comment_block_and_stop_at_the_first_empty_type() {
        let mut text = "c\n".repeat(super::SKIPPED_LINES);
        text.push_str("H,Culture_1_part_2,Tournament,SDAutoX,H,Chopper_1_part_1,,,,\r\n");
        text.push_str(",x,CO_MIN,1\r\n");
        text.push_str("NITRO,0,CO_MIN,1,,,H,ignored\r\n");
        text.push_str("SQ,muscle,H,\r\n");
        let rows = super::parse(&text);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].conditions, vec![("Tournament".into(), "SDAutoX".into()), ("H".into(), "Chopper_1_part_1".into())]);
        assert_eq!(rows[1].conditions, vec![("CO_MIN".into(), "1".into())]);
        assert_eq!(rows[2].conditions, vec![("H".into(), String::new())]);
    }
}
