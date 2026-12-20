//! What a plugin's card shows: the items its `hs_event` answers with, read and checked. The
//! window draws them with its own controls (`app/plugins.rs`); a plugin never draws anything.

use serde_json::{Map, Value};

/// The most items a card draws, and how deep rows and groups may nest.
pub const MAX_ITEMS: usize = 500;
pub const MAX_DEPTH: usize = 6;
/// The most JSON a card may keep between its events.
pub const MAX_STATE: usize = 4 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Heading(String),
    Text(String),
    Separator,
    Button { id: String, label: String, enabled: bool },
    Number { id: String, label: String, value: Option<f64>, min: f64, max: f64, step: f64, unit: String, whole: bool },
    Bool { id: String, label: String, value: Option<bool> },
    Choice { id: String, label: String, options: Vec<String>, value: Option<String> },
    Field { id: String, label: String, value: Option<String>, multiline: bool },
    Row(Vec<Item>),
    Group { label: String, items: Vec<Item>, open: bool },
}

/// An id a click or a change can name: 1 to 64 bytes.
fn field_id(v: &Value) -> Option<String> {
    v.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && s.len() <= 64).map(str::to_owned)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().chars().take(2000).collect()
}

/// Reads a list of items. Items of a type the host doesn't draw, or without the id they need,
/// are left out; past [`MAX_ITEMS`] or [`MAX_DEPTH`] the rest are left out too.
pub fn parse(list: &Value) -> Vec<Item> {
    let mut count = 0;
    parse_at(list, 0, &mut count)
}

fn parse_at(list: &Value, depth: usize, count: &mut usize) -> Vec<Item> {
    let mut out = Vec::new();
    let Some(list) = list.as_array() else { return out };
    if depth >= MAX_DEPTH {
        return out;
    }
    for v in list {
        if *count >= MAX_ITEMS {
            break;
        }
        let label = || {
            let l = text(v, "label");
            if l.is_empty() { field_id(v).unwrap_or_default() } else { l }
        };
        let item = match v.get("type").and_then(Value::as_str).unwrap_or_default() {
            "heading" => Some(Item::Heading(text(v, "text"))),
            "text" => Some(Item::Text(text(v, "text"))),
            "separator" => Some(Item::Separator),
            "button" => field_id(v).map(|id| Item::Button { label: label(), enabled: v.get("enabled").and_then(Value::as_bool).unwrap_or(true), id }),
            t @ ("number" | "int") => field_id(v).map(|id| {
                let whole = t == "int";
                let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite());
                let (min, max) = (num("min").unwrap_or(-1e9), num("max").unwrap_or(1e9));
                Item::Number { label: label(), value: num("value"), min: min.min(max), max: max.max(min), step: num("step").unwrap_or(if whole { 1.0 } else { 0.1 }), unit: text(v, "unit"), whole, id }
            }),
            "bool" => field_id(v).map(|id| Item::Bool { label: label(), value: v.get("value").and_then(Value::as_bool), id }),
            "choice" => field_id(v).map(|id| {
                let options: Vec<String> = v.get("options").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned).take(200).collect()).unwrap_or_default();
                Item::Choice { label: label(), value: v.get("value").and_then(Value::as_str).map(str::to_owned), options, id }
            }),
            "string" => field_id(v).map(|id| Item::Field { label: label(), value: v.get("value").and_then(Value::as_str).map(str::to_owned), multiline: v.get("multiline").and_then(Value::as_bool).unwrap_or(false), id }),
            "row" => Some(Item::Row(parse_at(v.get("items").unwrap_or(&Value::Null), depth + 1, count))),
            "group" => Some(Item::Group { label: text(v, "label"), items: parse_at(v.get("items").unwrap_or(&Value::Null), depth + 1, count), open: v.get("open").and_then(Value::as_bool).unwrap_or(true) }),
            _ => None,
        };
        if let Some(i) = item {
            *count += 1;
            out.push(i);
        }
    }
    out
}

/// The value a field shows: the one the answer gave, else the one it had, else the plainest
/// value of its kind. A value the field can't show counts as none.
pub fn field_value(item: &Item, kept: Option<&Value>) -> Option<(String, Value)> {
    match item {
        Item::Number { id, value, min, max, whole, .. } => {
            let v = value.or_else(|| kept.and_then(Value::as_f64)).unwrap_or(0.0_f64.clamp(*min, *max));
            let v = if *whole { v.round() } else { v }.clamp(*min, *max);
            Some((id.clone(), if *whole { Value::from(v as i64) } else { Value::from(v) }))
        }
        Item::Bool { id, value, .. } => Some((id.clone(), Value::Bool(value.or_else(|| kept.and_then(Value::as_bool)).unwrap_or(false)))),
        Item::Choice { id, value, options, .. } => {
            let v = value.clone().or_else(|| kept.and_then(Value::as_str).map(str::to_owned)).filter(|v| options.contains(v));
            v.map(|v| (id.clone(), Value::String(v)))
        }
        Item::Field { id, value, .. } => Some((id.clone(), Value::String(value.clone().or_else(|| kept.and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()))),
        _ => None,
    }
}

/// The values of every field in `items`, for the next event.
pub fn values(items: &[Item], kept: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    fn walk(items: &[Item], kept: &Map<String, Value>, out: &mut Map<String, Value>) {
        for i in items {
            match i {
                Item::Row(inner) | Item::Group { items: inner, .. } => walk(inner, kept, out),
                _ => {
                    let id = match i {
                        Item::Number { id, .. } | Item::Bool { id, .. } | Item::Choice { id, .. } | Item::Field { id, .. } => id,
                        _ => continue,
                    };
                    if let Some((k, v)) = field_value(i, kept.get(id)) {
                        out.insert(k, v);
                    }
                }
            }
        }
    }
    walk(items, kept, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn items_read_with_their_fields_and_unknown_ones_are_left_out() {
        let items = parse(&json!([
            {"type": "heading", "text": "Hi"},
            {"type": "button", "id": "go", "label": "Go"},
            {"type": "button", "label": "no id"},
            {"type": "int", "id": "n", "min": 1, "max": 5, "value": 3},
            {"type": "choice", "id": "c", "options": ["a", "b"]},
            {"type": "hologram", "id": "h"},
            {"type": "row", "items": [{"type": "bool", "id": "b", "label": "B"}]},
            {"type": "group", "label": "More", "open": false, "items": [{"type": "string", "id": "s"}]}
        ]));
        assert_eq!(items.len(), 6);
        assert_eq!(items[1], Item::Button { id: "go".into(), label: "Go".into(), enabled: true });
        assert!(matches!(&items[2], Item::Number { whole: true, value: Some(v), .. } if *v == 3.0));
        assert!(matches!(&items[3], Item::Choice { label, .. } if label == "c"), "a field without a label is named by its id");
        assert!(matches!(&items[5], Item::Group { open: false, items, .. } if items.len() == 1));
    }

    #[test]
    fn there_are_limits_on_count_and_depth() {
        let many: Vec<Value> = (0..800).map(|i| json!({"type": "text", "text": i.to_string()})).collect();
        assert_eq!(parse(&Value::Array(many)).len(), MAX_ITEMS);
        let mut deep = json!([{"type": "text", "text": "bottom"}]);
        for _ in 0..10 {
            deep = json!([{"type": "row", "items": deep}]);
        }
        fn depth(items: &[Item]) -> usize {
            items.iter().map(|i| if let Item::Row(r) = i { 1 + depth(r) } else { 0 }).max().unwrap_or(0)
        }
        assert_eq!(depth(&parse(&deep)), MAX_DEPTH, "rows nest at most this deep");
    }

    #[test]
    fn field_values_come_from_the_answer_then_what_was_kept() {
        let items = parse(&json!([
            {"type": "number", "id": "x", "min": 0, "max": 10},
            {"type": "int", "id": "n", "min": 1, "max": 5, "value": 9},
            {"type": "choice", "id": "c", "options": ["a", "b"]},
            {"type": "bool", "id": "b"}
        ]));
        let kept = json!({"x": 20.0, "c": "z", "b": true});
        let v = values(&items, kept.as_object().unwrap());
        assert_eq!(v["x"], json!(10.0), "kept values are brought into range");
        assert_eq!(v["n"], json!(5));
        assert!(!v.contains_key("c"), "a choice the field doesn't offer counts as none");
        assert_eq!(v["b"], json!(true));
    }
}
