//! One Details row per skill name. The game logs some skills under more than one ID with the
//! same name: Guardian spear's auto attack, Daybreaking Slash, lands some hits as 73055 (the
//! skill you cast, with an icon) and others as 72923 (a hidden ID, no icon). Players see one
//! attack, so Details merges same-name IDs into one row under the ID that was cast.

use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Each ID's row ID. IDs that share a name map to the one cast most often, then the one with
/// the biggest amount, then the lowest; every other ID maps to itself. `amounts` holds every ID
/// the lists show (with its damage or healing), `casts` the player's casts as (time, skill).
pub(crate) fn aliases(
    amounts: &BTreeMap<u32, u64>,
    casts: &[(u64, u32)],
    name: impl Fn(u32) -> String,
) -> BTreeMap<u32, u32> {
    let mut cast_n: BTreeMap<u32, u64> = BTreeMap::new();
    for &(_, id) in casts {
        *cast_n.entry(id).or_default() += 1;
    }
    let mut ids: Vec<u32> = amounts.keys().copied().collect();
    ids.extend(
        cast_n
            .keys()
            .copied()
            .filter(|id| !amounts.contains_key(id)),
    );
    let mut by_name: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for id in ids {
        let n = name(id);
        if n.is_empty() {
            out.insert(id, id);
        } else {
            by_name.entry(n).or_default().push(id);
        }
    }
    for group in by_name.into_values() {
        let rank = |id: &u32| {
            (
                cast_n.get(id).copied().unwrap_or(0),
                amounts.get(id).copied().unwrap_or(0),
                std::cmp::Reverse(*id),
            )
        };
        let Some(&head) = group.iter().max_by_key(|id| rank(id)) else {
            continue;
        };
        for id in group {
            out.insert(id, head);
        }
    }
    out
}

/// For a saved Details: each of `keys` whose name has a row under another ID in `base`'s
/// `skills_out` or `heals`, mapped to that row's ID (the selected row's chart adds them in).
pub(crate) fn row_links(
    base: &Value,
    keys: impl IntoIterator<Item = u32>,
    name: impl Fn(u32) -> String,
) -> BTreeMap<u32, u32> {
    let mut by_name: BTreeMap<&str, u32> = BTreeMap::new();
    for list in ["skills_out", "heals"] {
        for r in base[list].as_array().into_iter().flatten() {
            if let (Some(n), Some(id)) = (r["name"].as_str(), r["id"].as_u64())
                && !n.is_empty()
            {
                by_name.entry(n).or_insert(id as u32);
            }
        }
    }
    keys.into_iter()
        .filter_map(|k| {
            let row = *by_name.get(name(k).as_str())?;
            (row != k).then_some((k, row))
        })
        .collect()
}

/// `rows` (Details skill rows: `id`, `name` and amounts) with same-name rows merged under their
/// row ID: amounts and counts add up, `min` and `max` keep the extremes, flags are true if any
/// row's is. Order follows each row ID's first row; callers sort afterwards.
pub(crate) fn merge_rows(rows: Vec<Value>, alias: &BTreeMap<u32, u32>) -> Vec<Value> {
    let mut order: Vec<u32> = Vec::new();
    let mut merged: BTreeMap<u32, Map<String, Value>> = BTreeMap::new();
    for row in rows {
        let Value::Object(row) = row else { continue };
        let Some(id) = row
            .get("id")
            .and_then(Value::as_u64)
            .and_then(|i| u32::try_from(i).ok())
        else {
            continue;
        };
        let head = alias.get(&id).copied().unwrap_or(id);
        let Some(into) = merged.get_mut(&head) else {
            let mut row = row;
            row.insert("id".into(), head.into());
            order.push(head);
            merged.insert(head, row);
            continue;
        };
        for (k, v) in row {
            if k == "id" || k == "name" {
                continue;
            }
            let cur = into.get(&k);
            let next = match (k.as_str(), cur, &v) {
                (_, None, _) => v,
                ("min", Some(a), b) => {
                    Value::from(a.as_u64().unwrap_or(0).min(b.as_u64().unwrap_or(0)))
                }
                ("max", Some(a), b) => {
                    Value::from(a.as_u64().unwrap_or(0).max(b.as_u64().unwrap_or(0)))
                }
                (_, Some(Value::Bool(a)), Value::Bool(b)) => Value::Bool(*a || *b),
                (_, Some(a), b) => match (a.as_u64(), b.as_u64()) {
                    (Some(a), Some(b)) => Value::from(a.saturating_add(b)),
                    _ => a.clone(),
                },
            };
            into.insert(k, next);
        }
    }
    order
        .into_iter()
        .filter_map(|h| merged.remove(&h))
        .map(Value::Object)
        .collect()
}

/// `casts` with each skill replaced by its row ID, so a merged row counts every cast.
pub(crate) fn alias_casts(casts: &mut [(u64, u32)], alias: &BTreeMap<u32, u32>) {
    for c in casts {
        if let Some(&h) = alias.get(&c.1) {
            c.1 = h;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn name(id: u32) -> String {
        match id {
            72923 | 73055 => "Daybreaking Slash".into(),
            5 => "Other".into(),
            _ => String::new(),
        }
    }

    #[test]
    fn same_name_ids_join_the_cast_one() {
        let amounts = BTreeMap::from([(72923, 92_800), (73055, 87_500), (5, 10), (9, 3)]);
        let casts = [(100, 73055), (900, 73055)];
        let a = aliases(&amounts, &casts, name);
        assert_eq!(a[&72923], 73055);
        assert_eq!(a[&73055], 73055);
        assert_eq!(a[&5], 5);
        assert_eq!(a[&9], 9, "unnamed IDs never merge");
    }

    #[test]
    fn saved_details_link_hidden_ids_to_their_row() {
        let base = json!({"skills_out": [{"id": 73055, "name": "Daybreaking Slash"},
            {"id": 5, "name": "Other"}], "heals": []});
        let links = row_links(&base, [72923, 73055, 5, 9], name);
        assert_eq!(links, BTreeMap::from([(72923, 73055)]));
    }

    #[test]
    fn without_casts_the_biggest_wins() {
        let amounts = BTreeMap::from([(72923, 92_800), (73055, 87_500)]);
        assert_eq!(aliases(&amounts, &[], name)[&73055], 72923);
    }

    #[test]
    fn rows_add_up() {
        let a = BTreeMap::from([(72923, 73055), (73055, 73055), (5, 5)]);
        let rows = vec![
            json!({"id": 72923, "name": "Daybreaking Slash", "damage": 92_800, "hits": 82,
                "min": 900, "max": 1500, "condi": false, "crit": 40}),
            json!({"id": 5, "name": "Other", "damage": 10, "hits": 1}),
            json!({"id": 73055, "name": "Daybreaking Slash", "damage": 87_500, "hits": 77,
                "min": 800, "max": 1400, "condi": false, "block": 2}),
        ];
        let out = merge_rows(rows, &a);
        assert_eq!(out.len(), 2);
        assert_eq!(
            out[0],
            json!({"id": 73055, "name": "Daybreaking Slash", "damage": 180_300, "hits": 159,
                "min": 800, "max": 1500, "condi": false, "crit": 40, "block": 2})
        );
        assert_eq!(out[1]["id"], 5);
        let mut casts = [(1, 72923), (2, 5)];
        alias_casts(&mut casts, &a);
        assert_eq!(casts, [(1, 73055), (2, 5)]);
    }
}
