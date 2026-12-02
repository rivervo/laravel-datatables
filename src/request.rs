//! The DataTables request: `Yajra\DataTables\Utilities\Request` in the PHP package.

use laravel::http::Request;
use serde_json::{Map, Value};

use crate::helper::to_php_string;

/// The parameters jQuery DataTables sends with a server-side request: `draw`, `start`,
/// `length`, `search[value]`, `order[i][column|dir]`, and `columns[i][data|name|searchable|
/// orderable|search][value|regex]`, read the way the PHP package reads them.
#[derive(Debug, Clone)]
pub struct DataTablesRequest {
    input: Map<String, Value>,
    max_length: Option<u64>,
}

/// What [`DataTables`](crate::DataTables) reads a request from: a [`Request`] or a
/// [`DataTablesRequest`].
pub trait IntoDataTablesRequest {
    /// The DataTables request.
    ///
    /// # Errors
    ///
    /// Fails like [`Request::parse`] when the input can't be read.
    fn into_datatables_request(self) -> laravel::Result<DataTablesRequest>;
}

impl IntoDataTablesRequest for &Request {
    fn into_datatables_request(self) -> laravel::Result<DataTablesRequest> {
        DataTablesRequest::from_request(self)
    }
}

impl IntoDataTablesRequest for DataTablesRequest {
    fn into_datatables_request(self) -> laravel::Result<DataTablesRequest> {
        Ok(self)
    }
}

impl DataTablesRequest {
    /// Reads the input of `request` like PHP's `$request->input()`: its query string, with
    /// its JSON or form body on top once a middleware or the handler has read it with
    /// [`Request::load_input`]. DataTables sends `GET` requests by default; for `type: 'POST'`,
    /// call `request.load_input().await?` first.
    ///
    /// # Errors
    ///
    /// Fails like [`Request::parse`] when the body's input can't be read.
    pub fn from_request(request: &Request) -> laravel::Result<Self> {
        let mut input = request.uri().query().map(parse_query).unwrap_or_default();
        for (key, value) in request.parse::<Map<String, Value>>()? {
            input.insert(key, value);
        }
        Ok(Self::new(input))
    }

    /// Wraps input that you already have, such as `json!({ "draw": 1, "columns": [...] })`.
    pub fn new(input: Map<String, Value>) -> Self {
        Self {
            input,
            max_length: crate::config::current().max_length,
        }
    }

    pub(crate) fn set_max_length(&mut self, max_length: Option<u64>) {
        self.max_length = max_length;
    }

    /// The whole input, as the debug output's `input`.
    pub fn all(&self) -> &Map<String, Value> {
        &self.input
    }

    fn lookup(&self, key: &str) -> Option<&Value> {
        let mut segments = key.split('.');
        let mut current = self.input.get(segments.next()?)?;
        for segment in segments {
            current = match current {
                Value::Object(map) => map.get(segment)?,
                Value::Array(list) => list.get(segment.parse::<usize>().ok()?)?,
                _ => return None,
            };
        }
        Some(current).filter(|value| !value.is_null())
    }

    /// The `columns` input, as PHP's `(array) $request->input('columns')`.
    pub fn columns(&self) -> Vec<Value> {
        list(self.lookup("columns"))
    }

    fn column_count(&self) -> usize {
        self.columns().len()
    }

    /// Whether the request has a global search keyword.
    pub fn is_searchable(&self) -> bool {
        !self.keyword().is_empty()
    }

    /// Whether column `index`'s keyword is a regular expression.
    pub fn is_regex(&self, index: usize) -> bool {
        matches!(self.lookup(&format!("columns.{index}.search.regex")), Some(Value::String(text)) if text == "true")
    }

    /// The columns to sort by, in request order, as `(column index, "asc" | "desc")`.
    pub fn orderable_columns(&self) -> Vec<(usize, &'static str)> {
        let orders = list(self.lookup("order"));
        let mut orderable = Vec::new();
        for (position, _) in orders.iter().enumerate() {
            let Some(column) = self
                .lookup(&format!("order.{position}.column"))
                .and_then(as_integer)
                .and_then(|column| usize::try_from(column).ok())
            else {
                continue;
            };
            let direction = match self.lookup(&format!("order.{position}.dir")) {
                Some(Value::String(direction)) if direction.eq_ignore_ascii_case("asc") => "asc",
                _ => "desc",
            };
            if self.is_column_orderable(column) {
                orderable.push((column, direction));
            }
        }
        orderable
    }

    /// Whether the request asks for any sort.
    pub fn is_orderable(&self) -> bool {
        !list(self.lookup("order")).is_empty()
    }

    /// Whether column `index` may be sorted: `columns[index][orderable]`, `true` when missing.
    pub fn is_column_orderable(&self, index: usize) -> bool {
        flag(self.lookup(&format!("columns.{index}.orderable")))
    }

    /// The indexes of the searchable columns.
    pub fn searchable_column_index(&self) -> Vec<usize> {
        (0..self.column_count())
            .filter(|index| self.is_column_searchable(*index, false))
            .collect()
    }

    /// Whether column `index` is searchable and, when `column_search` is set, has a keyword.
    pub fn is_column_searchable(&self, index: usize, column_search: bool) -> bool {
        let searchable = match self.lookup(&format!("columns.{index}.searchable")) {
            None => true,
            Some(Value::Bool(searchable)) => *searchable,
            Some(Value::String(text)) => text == "true",
            Some(_) => false,
        };
        searchable && (!column_search || !self.column_keyword(index).is_empty())
    }

    /// Column `index`'s search keyword.
    pub fn column_keyword(&self, index: usize) -> String {
        prepare_keyword(self.lookup(&format!("columns.{index}.search.value")))
    }

    /// The global search keyword, `search[value]`.
    pub fn keyword(&self) -> String {
        prepare_keyword(self.lookup("search.value"))
    }

    /// Column `index`'s name: its `name` when set, else its `data`.
    pub fn column_name(&self, index: usize) -> Option<String> {
        let name = self.lookup(&format!("columns.{index}.name")).map(to_php_string);
        match name {
            Some(name) if !name.is_empty() => Some(name),
            _ => self.lookup(&format!("columns.{index}.data")).map(to_php_string),
        }
    }

    /// Whether the request asks for one page rather than every record.
    pub fn is_paginationable(&self) -> bool {
        if self.max_length() > 0 {
            return true;
        }
        self.lookup("start").is_some()
            && self
                .lookup("length")
                .is_some_and(|length| as_integer(length) != Some(-1))
    }

    /// The first record's offset, `start`.
    pub fn start(&self) -> i64 {
        self.lookup("start").and_then(as_integer).unwrap_or(0)
    }

    /// The page length, `length`, `10` when missing, capped at the maximum length.
    pub fn length(&self) -> i64 {
        let length = match self.lookup("length") {
            None => 10,
            Some(value) => as_integer(value).unwrap_or(10),
        };
        let max_length = self.max_length();
        if max_length > 0 && (length < 1 || length > max_length) {
            return max_length;
        }
        length
    }

    /// The maximum page length, `0` when there is none.
    pub fn max_length(&self) -> i64 {
        self.max_length.map_or(0, |max| i64::try_from(max).unwrap_or(i64::MAX))
    }

    /// The draw counter, `draw`.
    pub fn draw(&self) -> i64 {
        self.lookup("draw").and_then(as_integer).unwrap_or(0)
    }
}

fn list(value: Option<&Value>) -> Vec<Value> {
    match value {
        Some(Value::Array(list)) => list.clone(),
        Some(Value::Object(map)) => map.values().cloned().collect(),
        Some(other) => vec![other.clone()],
        None => Vec::new(),
    }
}

/// `columns[i][orderable]`: `true` when missing, else `== 'true'` as PHP compares.
fn flag(value: Option<&Value>) -> bool {
    match value {
        None => true,
        Some(Value::Bool(flag)) => *flag,
        Some(Value::String(text)) => text == "true",
        Some(_) => false,
    }
}

fn prepare_keyword(value: Option<&Value>) -> String {
    match value {
        Some(Value::Array(items)) => items.iter().map(to_php_string).collect::<Vec<_>>().join(" "),
        Some(value) => to_php_string(value),
        None => String::new(),
    }
}

/// PHP's `is_numeric($value) ? intval($value) : null`.
pub(crate) fn as_integer(value: &Value) -> Option<i64> {
    match value {
        Value::Number(number) => number.as_i64().or_else(|| number.as_f64().map(|float| float as i64)),
        Value::String(text) => {
            let text = text.trim();
            text.parse::<i64>().ok().or_else(|| {
                text.parse::<f64>()
                    .ok()
                    .filter(|float| float.is_finite())
                    .map(|float| float as i64)
            })
        }
        _ => None,
    }
}

/// Parses a query string with PHP's bracket syntax, such as `columns[0][data]=name`, into
/// nested objects. Empty brackets (`a[]=1`) append to a list.
pub(crate) fn parse_query(query: &str) -> Map<String, Value> {
    let mut input = Map::new();
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        let (head, rest) = match key.find('[') {
            Some(position) if position > 0 => (&key[..position], &key[position..]),
            _ => (key.as_ref(), ""),
        };
        let mut segments = vec![head.to_owned()];
        let mut rest = rest;
        while let Some(stripped) = rest.strip_prefix('[') {
            let Some(end) = stripped.find(']') else { break };
            segments.push(stripped[..end].to_owned());
            rest = &stripped[end + 1..];
        }
        insert(&mut input, &segments, Value::String(value.into_owned()));
    }
    input
}

fn insert(map: &mut Map<String, Value>, segments: &[String], value: Value) {
    let Some((first, rest)) = segments.split_first() else {
        return;
    };
    if rest.is_empty() {
        map.insert(first.clone(), value);
        return;
    }
    let entry = map.entry(first.clone()).or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    let Value::Object(next) = entry else { return };
    if rest[0].is_empty() {
        let key = next.len().to_string();
        let mut rest = rest.to_vec();
        rest[0] = key;
        insert(next, &rest, value);
    } else {
        insert(next, rest, value);
    }
}
