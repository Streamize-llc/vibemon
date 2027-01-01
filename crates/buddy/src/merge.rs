//! Puts together what was changed in two places since both last agreed: an app
//! the person made keeps things, and they tick one on the phone while they
//! type another on this computer. Neither should undo the other.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What changed between `base` and `theirs`, put onto `mine`. Objects go by
/// name and lists by the `id` of their items. Where both changed the same
/// value, theirs stays. A thing one side took away and the other changed is
/// kept: what a person typed is never dropped for a deletion elsewhere.
pub fn merge(base: &Value, theirs: &Value, mine: &Value) -> Value {
    if theirs == base || theirs == mine {
        return mine.clone();
    }
    if mine == base {
        return theirs.clone();
    }
    match (theirs, mine) {
        (Value::Object(t), Value::Object(m)) => {
            let none = Map::new();
            object(base.as_object().unwrap_or(&none), t, m)
        }
        (Value::Array(t), Value::Array(m)) => {
            let none = Vec::new();
            list(base.as_array().unwrap_or(&none), t, m).unwrap_or_else(|| theirs.clone())
        }
        _ => theirs.clone(),
    }
}

/// One thing as the three sides have it. Nothing when all of them, or the
/// side that did not touch it, are without it.
fn one(base: Option<&Value>, theirs: Option<&Value>, mine: Option<&Value>) -> Option<Value> {
    match (theirs, mine) {
        (Some(t), Some(m)) => Some(merge(base.unwrap_or(&Value::Null), t, m)),
        (Some(t), None) => (base != Some(t)).then(|| t.clone()),
        (None, Some(m)) => (base != Some(m)).then(|| m.clone()),
        (None, None) => None,
    }
}

fn object(
    base: &Map<String, Value>,
    theirs: &Map<String, Value>,
    mine: &Map<String, Value>,
) -> Value {
    let mut out = Map::new();
    for key in mine.keys().chain(theirs.keys()) {
        if out.contains_key(key) {
            continue;
        }
        if let Some(v) = one(base.get(key), theirs.get(key), mine.get(key)) {
            out.insert(key.clone(), v);
        }
    }
    Value::Object(out)
}

/// What an item of a list goes by: its id, or itself when it is a plain word
/// or number, as in a list of what is ticked.
fn name(v: &Value) -> Option<String> {
    match v {
        Value::Object(o) => match o.get("id")? {
            id @ (Value::String(_) | Value::Number(_)) => Some(format!("id {id}")),
            _ => None,
        },
        Value::String(_) | Value::Number(_) => Some(v.to_string()),
        _ => None,
    }
}
type Named<'a> = (Vec<String>, BTreeMap<String, &'a Value>);
/// A list by name. Nothing when an item has none or two share one.
fn named(list: &[Value]) -> Option<Named<'_>> {
    let mut order = Vec::with_capacity(list.len());
    let mut by = BTreeMap::new();
    for v in list {
        let n = name(v)?;
        if by.insert(n.clone(), v).is_some() {
            return None;
        }
        order.push(n)
    }
    Some((order, by))
}

fn list(base: &[Value], theirs: &[Value], mine: &[Value]) -> Option<Value> {
    let ((b_order, b), (t_order, t), (m_order, m)) = (named(base)?, named(theirs)?, named(mine)?);
    // The order is mine when I moved things, and theirs otherwise.
    let both = |a: &[String], b: &BTreeMap<String, &Value>, c: &BTreeMap<String, &Value>| {
        a.iter()
            .filter(|n| b.contains_key(*n) && c.contains_key(*n))
            .cloned()
            .collect::<Vec<_>>()
    };
    let moved = both(&m_order, &b, &t) != both(&b_order, &m, &t);
    let (first, second) = if moved {
        (&m_order, &t_order)
    } else {
        (&t_order, &m_order)
    };
    let mut order = first.clone();
    for (i, n) in second.iter().enumerate() {
        if order.contains(n) {
            continue;
        }
        // Next to what it stood after in its own list.
        let after = second[..i]
            .iter()
            .rev()
            .find_map(|p| order.iter().position(|o| o == p));
        order.insert(after.map_or(0, |at| at + 1), n.clone())
    }
    Some(Value::Array(
        order
            .iter()
            .filter_map(|n| one(b.get(n).copied(), t.get(n).copied(), m.get(n).copied()))
            .collect(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_tick_on_the_phone_and_a_new_line_on_the_computer_both_stay() {
        let base = json!({"day": "2026-12-30", "todo": [{"id": 1, "text": "Shoot", "done": false}, {"id": 2, "text": "Price", "done": false}]});
        let phone = json!({"day": "2026-12-30", "todo": [{"id": 1, "text": "Shoot", "done": true}, {"id": 2, "text": "Price", "done": false}]});
        let mine = json!({"day": "2027-01-04", "todo": [{"id": 1, "text": "Shoot it", "done": false}, {"id": 2, "text": "Price", "done": false}, {"id": 3, "text": "Letter", "done": false}]});
        assert_eq!(
            merge(&base, &phone, &mine),
            json!({"day": "2027-01-04", "todo": [{"id": 1, "text": "Shoot it", "done": true}, {"id": 2, "text": "Price", "done": false}, {"id": 3, "text": "Letter", "done": false}]})
        );
    }
    #[test]
    fn one_side_alone_is_taken_as_it_is() {
        let (a, b) = (json!({"n": 1}), json!({"n": 2, "x": [1, 1]}));
        assert_eq!(merge(&a, &b, &a), b);
        assert_eq!(merge(&a, &a, &b), b);
        assert_eq!(merge(&Value::Null, &b, &Value::Null), b);
        // Merging the same change again changes nothing.
        assert_eq!(merge(&a, &b, &merge(&a, &b, &a)), b);
    }
    #[test]
    fn the_same_value_changed_twice_goes_to_the_phone() {
        let out = merge(&json!({"n": 1}), &json!({"n": 2}), &json!({"n": 3}));
        assert_eq!(out, json!({"n": 2}));
        // Kept from both sides although neither had anything before.
        let out = merge(&Value::Null, &json!({"a": 1}), &json!({"b": 2}));
        assert_eq!(out, json!({"a": 1, "b": 2}));
    }
    /// The game keeps its best round as a list for this reason.
    #[test]
    fn a_round_played_in_both_places_is_in_both_lists() {
        let out = merge(
            &json!({"best": [10]}),
            &json!({"best": [15]}),
            &json!({"best": [23]}),
        );
        assert!(out == json!({"best": [15, 23]}) || out == json!({"best": [23, 15]}));
    }
    #[test]
    fn a_deletion_holds_unless_the_other_side_changed_the_thing() {
        let base = json!([{"id": "a", "t": 1}, {"id": "b", "t": 1}, {"id": "c", "t": 1}]);
        let phone = json!([{"id": "b", "t": 1}, {"id": "c", "t": 1}]);
        let mine = json!([{"id": "a", "t": 1}, {"id": "b", "t": 5}]);
        assert_eq!(merge(&base, &phone, &mine), json!([{"id": "b", "t": 5}]));
        let typed = json!([{"id": "a", "t": 9}, {"id": "b", "t": 1}, {"id": "c", "t": 1}]);
        assert_eq!(merge(&base, &phone, &typed)[0], json!({"id": "a", "t": 9}));
        // The same with names instead of ids.
        let out = merge(
            &json!({"x": 1, "y": 1}),
            &json!({"y": 1}),
            &json!({"x": 1, "y": 2}),
        );
        assert_eq!(out, json!({"y": 2}));
    }
    #[test]
    fn a_list_of_ticks_goes_by_the_words_in_it() {
        let out = merge(&json!(["a"]), &json!(["a", "b"]), &json!(["a", "c"]));
        let mut out: Vec<_> = out
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        out.sort_unstable();
        assert_eq!(out, ["a", "b", "c"]);
        assert_eq!(
            merge(&json!(["a", "b"]), &json!(["b"]), &json!(["a", "b", "c"])),
            json!(["b", "c"])
        );
    }
    #[test]
    fn a_new_order_from_either_side_holds() {
        let l = |s: &str| Value::Array(s.chars().map(|c| json!({"id": c.to_string()})).collect());
        let order = |v: &Value| {
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x["id"].as_str().unwrap())
                .collect::<String>()
        };
        assert_eq!(order(&merge(&l("abc"), &l("cab"), &l("abcd"))), "cdab");
        assert_eq!(order(&merge(&l("abc"), &l("abxc"), &l("cba"))), "cbxa");
    }
    #[test]
    fn a_list_without_names_goes_to_the_phone_whole() {
        let out = merge(&json!([[1], [2]]), &json!([[1], [3]]), &json!([[9], [2]]));
        assert_eq!(out, json!([[1], [3]]));
        let twice = json!([{"id": 1}, {"id": 1}]);
        assert_eq!(merge(&json!([]), &twice, &json!([{"id": 2}])), twice);
    }
}
