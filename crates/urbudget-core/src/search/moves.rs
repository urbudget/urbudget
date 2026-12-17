//! A typed read of the budget's movement history, `Budget.extra["moneyMoves"]` (plan section 6,
//! "Fields"), as desktop/src/moves.ts lists it: each recorded change to a category's Assigned,
//! and one separate line for what was never itemised. Search reads only these fields; it never
//! walks the rest of `extra`.
use crate::domain::Budget;
use serde::Serialize;
use serde_json::Value;

/// How a move came about. Entries written before moves were itemised have no kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MoveKind {
    Assign,
    Move,
    QuickAssign,
    Merge,
    /// No kind or no changes: an older entry, shown only as its own record.
    Unitemized,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub category_id: String,
    pub amount: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoneyMove {
    /// Its position in the history (desktop's line key).
    pub index: usize,
    pub at: String,
    pub month: String,
    pub kind: MoveKind,
    /// The quick-assign option, or the merged category's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    pub changes: Vec<Change>,
}

/// Every readable entry, in stored order. An entry that isn't an object, or has no month, is
/// passed over.
pub fn read(b: &Budget) -> Vec<MoneyMove> {
    let Some(list) = b.extra.get("moneyMoves").and_then(Value::as_array) else { return vec![] };
    list.iter()
        .enumerate()
        .filter_map(|(index, m)| {
            let text = |k: &str| m.get(k).and_then(Value::as_str).map(str::to_owned);
            let month = text("month")?;
            let changes: Vec<Change> = m
                .get("changes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|c| Some(Change { category_id: c.get("categoryId")?.as_str()?.to_owned(), amount: c.get("amount")?.as_i64()? }))
                .collect();
            let kind = match text("kind").as_deref() {
                Some("assign") => MoveKind::Assign,
                Some("move") => MoveKind::Move,
                Some("quickAssign") => MoveKind::QuickAssign,
                Some("merge") => MoveKind::Merge,
                _ => MoveKind::Unitemized,
            };
            let kind = if changes.is_empty() { MoveKind::Unitemized } else { kind };
            Some(MoneyMove { index, at: text("at").unwrap_or_default(), month, kind, detail: text("detail"), changes })
        })
        .collect()
}

/// One category's moves in a month, oldest first, and what they leave unexplained.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryMoves {
    pub moves: Vec<(usize, i64)>,
    /// Assigned less the itemised changes, when there are itemised changes and they don't add up
    /// (desktop's "Earlier changes · Not itemised" line), labelled apart from the moves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unitemized: Option<i64>,
}

/// As `categoryMoves` in desktop/src/moves.ts: the itemised changes to `category` in `month`, and
/// the difference from `assigned` when they don't add up to it.
pub fn category_moves(moves: &[MoneyMove], category: &str, month: &str, assigned: i64) -> CategoryMoves {
    let lines: Vec<(usize, i64)> = moves
        .iter()
        .filter(|m| m.month == month)
        .filter_map(|m| {
            let amount: i64 = m.changes.iter().filter(|c| c.category_id == category).map(|c| c.amount).sum();
            (amount != 0).then_some((m.index, amount))
        })
        .collect();
    let recorded: i64 = lines.iter().map(|(_, a)| a).sum();
    let unitemized = (!lines.is_empty() && recorded != assigned).then_some(assigned - recorded);
    CategoryMoves { moves: lines, unitemized }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn moves_read_typed_and_unitemized_apart() {
        let mut b = Budget::default();
        b.extra.insert("moneyMoves".into(), json!([
            {"at": "2026-12-01T10:00:00Z", "month": "2026-12", "description": "x", "kind": "assign", "changes": [{"categoryId": "food", "amount": 15000}]},
            {"at": "2026-12-02T10:00:00Z", "month": "2026-12", "description": "x", "kind": "move", "changes": [{"categoryId": "home", "amount": -2000}, {"categoryId": "food", "amount": 2000}]},
            {"at": "2026-11-02T10:00:00Z", "month": "2026-11", "description": "Older record"},
            "not a move",
            {"at": "2026-12-03T10:00:00Z", "description": "no month"}
        ]));
        let moves = read(&b);
        assert_eq!(moves.len(), 3);
        assert_eq!(moves[2].kind, MoveKind::Unitemized);
        // 200 assigned, 170 itemised: 30 shown separately as not itemised.
        let food = category_moves(&moves, "food", "2026-12", 20000);
        assert_eq!(food.moves, vec![(0, 15000), (1, 2000)]);
        assert_eq!(food.unitemized, Some(3000));
        // Itemised changes that add up leave nothing unexplained; none at all says nothing.
        assert_eq!(category_moves(&moves, "home", "2026-12", -2000).unitemized, None);
        assert_eq!(category_moves(&moves, "power", "2026-12", 5000).unitemized, None);
    }
}
