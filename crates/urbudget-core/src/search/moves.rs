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

/// One line of a category's moves in a month (`categoryMoves`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryMoveLine {
    /// Its position in the history: the line's key.
    pub index: usize,
    pub at: String,
    pub kind: MoveKind,
    /// The quick-assign option, or the merged category's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// The entry's own words, for a kind the apps don't name themselves.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What it changed the category's Assigned by.
    pub amount: i64,
    /// For a move, the category on the other side (the first other one it changed).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_category_id: Option<String>,
}

/// `categoryMoves`: a category's moves in a month, in the order they were made, and the "Earlier
/// changes · Not itemised" line's amount.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryMovesRead {
    /// The category's Assigned in the month.
    pub assigned: i64,
    pub moves: Vec<CategoryMoveLine>,
    /// Assigned less the itemised moves, when there are moves and they don't add up to it; null
    /// otherwise. Shown before the moves.
    pub earlier: Option<i64>,
}

/// `categoryMoves` for `category` in `month` ("YYYY-MM").
pub fn category_moves_read(b: &Budget, category: &str, month: &str) -> Result<CategoryMovesRead, String> {
    if !crate::domain::valid_month(month) {
        return Err(crate::t!("Invalid month"));
    }
    let assigned: i64 = b.assignments.iter().filter(|a| a.category_id == category && a.month == month).map(|a| a.amount).sum();
    let all = read(b);
    let found = category_moves(&all, category, month, assigned);
    let raw = b.extra.get("moneyMoves").and_then(Value::as_array);
    let moves = found.moves.iter().filter_map(|(index, amount)| {
        let m = all.iter().find(|m| m.index == *index)?;
        let description = raw.and_then(|list| list.get(*index)).and_then(|v| v.get("description")).and_then(Value::as_str)
            .filter(|d| !d.trim().is_empty()).map(str::to_owned);
        Some(CategoryMoveLine {
            index: *index,
            at: m.at.clone(),
            kind: m.kind,
            detail: m.detail.clone().filter(|d| !d.trim().is_empty()),
            description,
            amount: *amount,
            other_category_id: m.changes.iter().find(|c| c.category_id != category).map(|c| c.category_id.clone()),
        })
    }).collect();
    Ok(CategoryMovesRead { assigned, moves, earlier: found.unitemized })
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

    #[test]
    fn category_moves_read_names_each_line_and_the_earlier_difference() {
        let mut b = Budget::default();
        b.extra.insert("moneyMoves".into(), json!([
            {"at": "a", "month": "2026-12", "description": "x", "kind": "assign", "changes": [{"categoryId": "food", "amount": 15000}]},
            {"at": "b", "month": "2026-12", "description": "x", "kind": "move", "changes": [{"categoryId": "home", "amount": -2000}, {"categoryId": "food", "amount": 2000}]},
            {"at": "c", "month": "2026-12", "description": "Covered rent", "kind": "cover", "changes": [{"categoryId": "food", "amount": -1000}]}
        ]));
        b.assignments.push(crate::domain::Assignment { extra: Default::default(), month: "2026-12".into(), category_id: "food".into(), amount: 20000 });
        let read = category_moves_read(&b, "food", "2026-12").unwrap();
        assert_eq!(read.assigned, 20000);
        assert_eq!(read.moves.iter().map(|m| (m.index, m.amount)).collect::<Vec<_>>(), vec![(0, 15000), (1, 2000), (2, -1000)]);
        assert_eq!(read.moves[1].other_category_id.as_deref(), Some("home"));
        assert_eq!((read.moves[2].kind, read.moves[2].description.as_deref()), (MoveKind::Unitemized, Some("Covered rent")));
        // 200 assigned, 160 itemised: 40 earlier.
        assert_eq!(read.earlier, Some(4000));
        // No moves: no earlier line, whatever is assigned.
        assert_eq!(category_moves_read(&b, "food", "2026-11").unwrap().earlier, None);
    }
}
