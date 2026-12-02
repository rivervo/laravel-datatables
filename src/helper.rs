//! Array and string helpers: `Yajra\DataTables\Utilities\Helper` and the parts of Laravel's
//! `Arr` and `Str` the PHP package relies on.

use std::cmp::Ordering;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Map, Value};

/// PHP's `Arr::get`: the key itself when the array has it, else the value at its dot path.
pub(crate) fn arr_get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    if let Value::Object(map) = value
        && let Some(found) = map.get(key)
    {
        return Some(found);
    }
    let mut current = value;
    for segment in key.split('.') {
        current = match current {
            Value::Object(map) => map.get(segment)?,
            Value::Array(list) => list.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(current)
}

/// PHP's `Arr::set`: sets the value at a dot path, making the arrays on the way.
pub(crate) fn arr_set(map: &mut Map<String, Value>, key: &str, value: Value) {
    let mut segments: Vec<&str> = key.split('.').collect();
    let last = segments.pop().unwrap_or_default();
    let mut current = map;
    for segment in segments {
        let entry = current
            .entry(segment.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        if !entry.is_object() {
            *entry = Value::Object(Map::new());
        }
        let Value::Object(next) = entry else { unreachable!() };
        current = next;
    }
    current.insert(last.to_owned(), value);
}

/// PHP's `Arr::forget`: removes the key itself, else the value at its dot path.
pub(crate) fn arr_forget(map: &mut Map<String, Value>, key: &str) {
    if map.shift_remove(key).is_some() {
        return;
    }
    let mut segments: Vec<&str> = key.split('.').collect();
    let last = segments.pop().unwrap_or_default();
    let mut current = map;
    for segment in segments {
        match current.get_mut(segment) {
            Some(Value::Object(next)) => current = next,
            _ => return,
        }
    }
    current.shift_remove(last);
}

/// PHP's `(string) $value`.
pub(crate) fn to_php_string(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::Bool(true) => "1".to_owned(),
        Value::Bool(false) => String::new(),
        Value::Number(number) => number.to_string(),
        Value::String(text) => text.clone(),
        Value::Array(_) => "Array".to_owned(),
        Value::Object(_) => String::new(),
    }
}

/// PHP's truthiness of a value: `null`, `false`, `0`, `""`, `"0"`, and `[]` are false.
pub(crate) fn is_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(flag) => *flag,
        Value::Number(number) => number.as_f64().is_some_and(|number| number != 0.0),
        Value::String(text) => !text.is_empty() && text != "0",
        Value::Array(list) => !list.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// PHP's `is_numeric`.
pub(crate) fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => {
            let text = text.trim();
            if text.chars().any(|character| character.is_ascii_digit())
                && text
                    .chars()
                    .all(|character| character.is_ascii_digit() || "+-.eE".contains(character))
            {
                text.parse::<f64>().ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Laravel's `e()`: `htmlspecialchars` with double encoding, as the PHP package escapes columns.
pub fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            other => escaped.push(other),
        }
    }
    escaped
}

/// `Helper::wildcardLikeString`: `%` around every character, in lower case.
pub(crate) fn wildcard_like_string(text: &str) -> String {
    let mut wild = String::from("%");
    for character in text.chars() {
        wild.push(character);
        wild.push('%');
    }
    wild.to_lowercase()
}

/// `Helper::extractColumnName`: the column or its alias in `table.column as alias`.
pub(crate) fn extract_column_name(text: &str, wants_alias: bool) -> String {
    let lower = text.to_lowercase();
    let matches: Vec<&str> = lower.split(" as ").collect();
    if matches.len() > 1 {
        return if wants_alias {
            matches[matches.len() - 1].to_owned()
        } else {
            matches[0].to_owned()
        };
    }
    match text.find('.') {
        Some(position) if position > 0 => text.rsplit('.').next().unwrap_or(text).to_owned(),
        _ => text.to_owned(),
    }
}

/// `Helper::includeInArray`: adds `name` at position `order`, or at the end.
pub(crate) fn include_in_array(
    name: &str,
    content: Value,
    order: Option<usize>,
    data: Map<String, Value>,
) -> Map<String, Value> {
    match order {
        Some(order) if order < data.len() => {
            let mut result = Map::new();
            let mut rest = Vec::new();
            for (position, (key, value)) in data.into_iter().enumerate() {
                if position < order {
                    result.insert(key, value);
                } else {
                    rest.push((key, value));
                }
            }
            result.insert(name.to_owned(), content);
            for (key, value) in rest {
                result.insert(key, value);
            }
            result
        }
        _ => {
            let mut data = data;
            data.insert(name.to_owned(), content);
            data
        }
    }
}

static COLUMN_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[\p{L}\p{N}_.\-> ]+$").expect("valid regex"));
static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[.*?\]").expect("valid regex"));

/// The PHP package's check of a requested column name: only letters, digits, `_`, `.`, `-`,
/// `>`, and spaces, once `[...]` parts are removed.
pub(crate) fn is_valid_column_name(column: &str) -> bool {
    COLUMN_NAME.is_match(&BRACKETS.replace_all(column, ""))
}

/// PHP's `strnatcmp`, or `strnatcasecmp` when `ignore_case` is set: digit runs compare as
/// numbers, everything else character by character.
pub(crate) fn natural_compare(left: &str, right: &str, ignore_case: bool) -> Ordering {
    let (left, right) = if ignore_case {
        (left.to_lowercase(), right.to_lowercase())
    } else {
        (left.to_owned(), right.to_owned())
    };
    let mut a = left.chars().peekable();
    let mut b = right.chars().peekable();
    loop {
        match (a.peek().copied(), b.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut first = String::new();
                while let Some(digit) = a.peek().copied().filter(char::is_ascii_digit) {
                    first.push(digit);
                    a.next();
                }
                let mut second = String::new();
                while let Some(digit) = b.peek().copied().filter(char::is_ascii_digit) {
                    second.push(digit);
                    b.next();
                }
                let first = first.trim_start_matches('0');
                let second = second.trim_start_matches('0');
                let ordering = first.len().cmp(&second.len()).then_with(|| first.cmp(second));
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                a.next();
                b.next();
            }
        }
    }
}
