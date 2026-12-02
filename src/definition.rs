//! What every engine shares: `DataTableAbstract`'s column definitions and the row processing of
//! `DataProcessor` and `RowProcessor` in the PHP package.

use std::sync::Arc;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::config::{ColumnList, DataTablesConfig};
use crate::error::DataTablesError;
use crate::helper::{arr_forget, arr_get, arr_set, escape, include_in_array, is_truthy, to_php_string};
use crate::request::DataTablesRequest;

/// A closure that computes a value from a row.
pub(crate) type RowFn<T> = Arc<dyn Fn(&T) -> Value + Send + Sync>;

/// The row variables that aren't flattened or removed.
const EXCEPTIONS: [&str; 4] = ["DT_RowId", "DT_RowClass", "DT_RowData", "DT_RowAttr"];

pub(crate) fn row_fn<T, R: Serialize>(content: impl Fn(&T) -> R + Send + Sync + 'static) -> RowFn<T> {
    Arc::new(move |row| serde_json::to_value(content(row)).unwrap_or(Value::Null))
}

/// A row template: text, or a closure.
pub(crate) enum Template<T> {
    Text(String),
    Using(RowFn<T>),
}

impl<T> Template<T> {
    /// PHP's `Helper::compileContent`: a closure's value, or the text rendered as Blade.
    fn compile(&self, row: &T) -> Result<Value, DataTablesError> {
        match self {
            Self::Using(content) => Ok(content(row)),
            Self::Text(text) => {
                if text.contains("{{") || text.contains("{!!") {
                    return Err(DataTablesError::TemplateNotSupported(text.clone()));
                }
                Ok(Value::String(text.clone()))
            }
        }
    }
}

/// `$columnDef`, `$templates`, and the other settings of `DataTableAbstract`.
pub(crate) struct Definition<T> {
    pub(crate) index: bool,
    pub(crate) append: Vec<(String, RowFn<T>, Option<usize>)>,
    pub(crate) edit: Vec<(String, RowFn<T>)>,
    pub(crate) excess: Option<Vec<String>>,
    pub(crate) escape: Option<ColumnList>,
    pub(crate) raw: Option<Vec<String>>,
    pub(crate) blacklist: Option<Vec<String>>,
    pub(crate) whitelist: Option<ColumnList>,
    pub(crate) only: Option<Vec<String>>,
    pub(crate) extra_columns: Vec<String>,
    pub(crate) row_id: Option<Template<T>>,
    pub(crate) row_class: Option<Template<T>>,
    pub(crate) row_data: Vec<(String, Template<T>)>,
    pub(crate) row_attr: Vec<(String, Template<T>)>,
    pub(crate) appends: Map<String, Value>,
    pub(crate) total_records: Option<u64>,
    pub(crate) filtered_records: Option<u64>,
    pub(crate) skip_total_records: bool,
    pub(crate) skip_paging: bool,
    pub(crate) auto_filter: bool,
    pub(crate) min_search_length: usize,
}

impl<T> Default for Definition<T> {
    fn default() -> Self {
        Self {
            index: false,
            append: Vec::new(),
            edit: Vec::new(),
            excess: None,
            escape: None,
            raw: None,
            blacklist: None,
            whitelist: None,
            only: None,
            extra_columns: Vec::new(),
            row_id: None,
            row_class: None,
            row_data: Vec::new(),
            row_attr: Vec::new(),
            appends: Map::new(),
            total_records: None,
            filtered_records: None,
            skip_total_records: false,
            skip_paging: false,
            auto_filter: true,
            min_search_length: 0,
        }
    }
}

impl<T> Definition<T> {
    pub(crate) fn excess<'a>(&'a self, config: &'a DataTablesConfig) -> &'a [String] {
        self.excess.as_deref().unwrap_or(&config.columns.excess)
    }

    pub(crate) fn raw<'a>(&'a self, config: &'a DataTablesConfig) -> &'a [String] {
        self.raw.as_deref().unwrap_or(&config.columns.raw)
    }

    pub(crate) fn blacklist<'a>(&'a self, config: &'a DataTablesConfig) -> &'a [String] {
        self.blacklist.as_deref().unwrap_or(&config.columns.blacklist)
    }

    /// `isBlacklisted`: blacklisted, or missing from a whitelist.
    pub(crate) fn is_blacklisted(&self, column: &str, config: &DataTablesConfig) -> bool {
        if self.blacklist(config).iter().any(|name| name == column) {
            return true;
        }
        !self
            .whitelist
            .as_ref()
            .unwrap_or(&config.columns.whitelist)
            .contains(column)
    }

    /// `pushToBlacklist`.
    pub(crate) fn push_to_blacklist(&mut self, column: &str, config: &DataTablesConfig) {
        if !self.is_blacklisted(column, config) {
            let mut blacklist = self.blacklist(config).to_vec();
            blacklist.push(column.to_owned());
            self.blacklist = Some(blacklist);
        }
    }

    /// `validateMinLengthSearch`.
    pub(crate) fn validate_min_length_search(&mut self, request: &DataTablesRequest) -> Result<(), DataTablesError> {
        if request.is_searchable()
            && self.min_search_length > 0
            && request.keyword().chars().count() < self.min_search_length
        {
            self.total_records = Some(0);
            self.filtered_records = Some(0);
            return Err(DataTablesError::MinSearchLength(self.min_search_length));
        }
        Ok(())
    }

    /// `DataProcessor::process` for one row: added, edited, and removed columns, row variables,
    /// the row index, flattening, and escaping. `start` counts the rows.
    pub(crate) fn process_row(
        &self,
        row: &T,
        serialized: Value,
        start: &mut i64,
        object: bool,
        config: &DataTablesConfig,
    ) -> Result<Value, DataTablesError> {
        let index_column = config.index_column.as_str();
        let mut data = match serialized {
            Value::Object(map) => map,
            Value::Null => Map::new(),
            other => Map::from_iter([("0".to_owned(), other)]),
        };

        for (name, content, order) in &self.append {
            data = include_in_array(name, content(row), *order, data);
        }

        for (name, content) in &self.edit {
            if self.index && name == index_column {
                continue;
            }
            arr_set(&mut data, name, content(row));
        }

        self.row_value(&mut data, "DT_RowId", self.row_id.as_ref(), row)?;
        self.row_value(&mut data, "DT_RowClass", self.row_class.as_ref(), row)?;
        Self::row_data(&mut data, "DT_RowData", &self.row_data, row)?;
        Self::row_data(&mut data, "DT_RowAttr", &self.row_attr, row)?;

        if let Some(only) = self.only.as_ref().filter(|only| !only.is_empty()) {
            let mut results = Map::new();
            let source = Value::Object(data);
            for column in only {
                arr_set(
                    &mut results,
                    column,
                    arr_get(&source, column).cloned().unwrap_or(Value::Null),
                );
            }
            for exception in EXCEPTIONS {
                if let Some(value) = arr_get(&source, exception).filter(|value| is_truthy(value)) {
                    arr_set(&mut results, exception, value.clone());
                }
            }
            data = results;
        }

        for column in self.excess(config) {
            arr_forget(&mut data, column);
        }

        if self.index {
            *start += 1;
            data.insert(index_column.to_owned(), Value::from(*start));
            for (name, content) in &self.edit {
                if name == index_column {
                    arr_set(&mut data, index_column, content(row));
                }
            }
        }

        let value = if object { Value::Object(data) } else { flatten(data) };

        Ok(self.escape_row(value, config))
    }

    fn row_value(
        &self,
        data: &mut Map<String, Value>,
        attribute: &str,
        template: Option<&Template<T>>,
        row: &T,
    ) -> Result<(), DataTablesError> {
        let value = match template {
            None => return Ok(()),
            Some(Template::Text(text)) if text.is_empty() => return Ok(()),
            Some(Template::Text(text)) => match arr_get(&Value::Object(data.clone()), text) {
                Some(value) if is_truthy(value) => value.clone(),
                _ => Template::Text(text.clone()).compile(row)?,
            },
            Some(template) => template.compile(row)?,
        };
        data.insert(attribute.to_owned(), value);
        Ok(())
    }

    fn row_data(
        data: &mut Map<String, Value>,
        attribute: &str,
        templates: &[(String, Template<T>)],
        row: &T,
    ) -> Result<(), DataTablesError> {
        if templates.is_empty() {
            return Ok(());
        }
        let mut values = Map::new();
        for (key, template) in templates {
            values.insert(key.clone(), template.compile(row)?);
        }
        data.insert(attribute.to_owned(), Value::Object(values));
        Ok(())
    }

    /// `DataProcessor::escapeColumns` for one row.
    pub(crate) fn escape_row(&self, row: Value, config: &DataTablesConfig) -> Value {
        let raw = self.raw(config);
        match self.escape.as_ref().unwrap_or(&config.columns.escape) {
            ColumnList::All => escape_all(row, "", raw),
            ColumnList::Only(columns) => {
                let Value::Object(mut map) = row else { return row };
                for column in columns.iter().filter(|column| !raw.contains(column)) {
                    let content = arr_get(&Value::Object(map.clone()), column)
                        .map(to_php_string)
                        .unwrap_or_default();
                    arr_set(&mut map, column, Value::String(escape(&content)));
                }
                Value::Object(map)
            }
        }
    }
}

/// `escapeRow`: escapes every string whose dot path isn't a raw column.
fn escape_all(value: Value, path: &str, raw: &[String]) -> Value {
    let child = |key: &str| {
        if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        }
    };
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, value)| {
                    let path = child(&key);
                    (key, escape_all(value, &path, raw))
                })
                .collect(),
        ),
        Value::Array(list) => Value::Array(
            list.into_iter()
                .enumerate()
                .map(|(index, value)| escape_all(value, &child(&index.to_string()), raw))
                .collect(),
        ),
        Value::String(text) if !raw.iter().any(|column| column == path) => Value::String(escape(&text)),
        other => other,
    }
}

/// `DataProcessor::flatten`, for `make(false)`: values by position, row variables by name.
fn flatten(data: Map<String, Value>) -> Value {
    if data.keys().any(|key| EXCEPTIONS.contains(&key.as_str())) {
        let mut result = Map::new();
        let mut position = 0;
        for (key, value) in data {
            if EXCEPTIONS.contains(&key.as_str()) {
                result.insert(key, value);
            } else {
                result.insert(position.to_string(), value);
                position += 1;
            }
        }
        Value::Object(result)
    } else {
        Value::Array(data.into_iter().map(|(_, value)| value).collect())
    }
}

/// `render` and `errorResponse`: the response body.
pub(crate) fn render(
    request: &DataTablesRequest,
    total: Option<u64>,
    filtered: Option<u64>,
    data: Vec<Value>,
    appends: Map<String, Value>,
) -> Map<String, Value> {
    let mut output = Map::new();
    output.insert("draw".to_owned(), Value::from(request.draw()));
    output.insert("recordsTotal".to_owned(), total.map_or(Value::Null, Value::from));
    output.insert("recordsFiltered".to_owned(), Value::from(filtered.unwrap_or(0)));
    output.insert("data".to_owned(), Value::Array(data));
    for (key, value) in appends {
        output.insert(key, value);
    }
    if crate::config::debugging() {
        output.insert("input".to_owned(), Value::Object(request.all().clone()));
    }
    output
}

/// `errorResponse`: fails with `error`, or answers with its message, as the `error` setting says.
pub(crate) fn error_output(
    error: laravel::Error,
    request: &DataTablesRequest,
    total: Option<u64>,
    config: &DataTablesConfig,
) -> laravel::Result<Map<String, Value>> {
    let message = config.error.as_deref().filter(|message| !message.is_empty());
    if message == Some("throw") || (message.is_none() && !crate::config::debugging()) {
        return Err(error);
    }

    tracing::error!(error = %error, "DataTables error");

    let mut output = Map::new();
    output.insert("draw".to_owned(), Value::from(request.draw()));
    output.insert("recordsTotal".to_owned(), total.map_or(Value::Null, Value::from));
    output.insert("recordsFiltered".to_owned(), Value::from(0));
    output.insert("data".to_owned(), Value::Array(Vec::new()));
    output.insert(
        "error".to_owned(),
        Value::String(match message {
            Some(message) => message.to_owned(),
            None => format!("Exception Message:\n\n{error}"),
        }),
    );
    Ok(output)
}

/// The JSON response, with `json.header` and `json.options`.
pub(crate) fn respond(output: Map<String, Value>, config: &DataTablesConfig) -> laravel::http::Response {
    use laravel::http::{IntoResponse, Json};

    let headers = config.json.header.clone();
    if config.json.options & crate::config::JSON_PRETTY_PRINT != 0 {
        let body = serde_json::to_string_pretty(&Value::Object(output)).unwrap_or_default();
        body.with_header("content-type", "application/json")
            .with_headers(headers)
    } else {
        Json(Value::Object(output)).with_headers(headers)
    }
}

/// The builder methods every engine has, from `DataTableAbstract`.
macro_rules! common_methods {
    () => {
        /// Adds a column computed from each row, at the end: PHP's `addColumn($name, fn ($row) => ...)`.
        #[must_use]
        pub fn add_column<R: serde::Serialize>(
            self,
            name: impl Into<String>,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            self.add_column_at(name, content, None)
        }

        /// Adds the row index column, `DT_RowIndex` unless `index_column` says otherwise.
        #[must_use]
        pub fn add_index_column(mut self) -> Self {
            self.def.index = true;
            self
        }

        /// Replaces a column's value, or a value at a dot path, with one computed from each row.
        #[must_use]
        pub fn edit_column<R: serde::Serialize>(
            mut self,
            name: impl Into<String>,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            self.def
                .edit
                .push((name.into(), crate::definition::row_fn(content)));
            self
        }

        /// Removes columns from the response, on top of the configured `excess` columns.
        #[must_use]
        pub fn remove_column<S: Into<String>>(mut self, names: impl IntoIterator<Item = S>) -> Self {
            let mut excess = self.def.excess(&self.config).to_vec();
            excess.extend(names.into_iter().map(Into::into));
            self.def.excess = Some(excess);
            self
        }

        /// Keeps only these columns (and the row variables) in each row.
        #[must_use]
        pub fn only<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
            self.def.only = Some(columns.into_iter().map(Into::into).collect());
            self
        }

        /// Escapes the HTML of these columns only. Every column is escaped by default.
        #[must_use]
        pub fn escape_columns(mut self, columns: crate::ColumnList) -> Self {
            self.def.escape = Some(columns);
            self
        }

        /// Lets these columns hold HTML, instead of the configured `raw` columns.
        #[must_use]
        pub fn raw_columns<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
            self.def.raw = Some(columns.into_iter().map(Into::into).collect());
            self
        }

        /// Lets these columns hold HTML, as well as the configured `raw` columns: PHP's
        /// `rawColumns($columns, true)`.
        #[must_use]
        pub fn merge_raw_columns<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
            let mut raw = self.config.columns.raw.clone();
            raw.extend(columns.into_iter().map(Into::into));
            self.def.raw = Some(raw);
            self
        }

        /// Sets each row's `DT_RowId`: the value of the column named `template` when the row
        /// has one, else the text itself.
        #[must_use]
        pub fn set_row_id(mut self, template: impl Into<String>) -> Self {
            self.def.row_id = Some(crate::definition::Template::Text(template.into()));
            self
        }

        /// Sets each row's `DT_RowId` from a closure.
        #[must_use]
        pub fn set_row_id_using<R: serde::Serialize>(
            mut self,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            self.def.row_id = Some(crate::definition::Template::Using(crate::definition::row_fn(
                content,
            )));
            self
        }

        /// Sets each row's `DT_RowClass`: the value of the column named `template` when the row
        /// has one, else the text itself.
        #[must_use]
        pub fn set_row_class(mut self, template: impl Into<String>) -> Self {
            self.def.row_class = Some(crate::definition::Template::Text(template.into()));
            self
        }

        /// Sets each row's `DT_RowClass` from a closure.
        #[must_use]
        pub fn set_row_class_using<R: serde::Serialize>(
            mut self,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            self.def.row_class = Some(crate::definition::Template::Using(crate::definition::row_fn(
                content,
            )));
            self
        }

        /// Sets each row's `DT_RowData` to these texts, replacing earlier ones.
        #[must_use]
        pub fn set_row_data<K: Into<String>, V: Into<String>>(
            mut self,
            data: impl IntoIterator<Item = (K, V)>,
        ) -> Self {
            self.def.row_data = data
                .into_iter()
                .map(|(key, value)| (key.into(), crate::definition::Template::Text(value.into())))
                .collect();
            self
        }

        /// Adds a `DT_RowData` entry computed from each row.
        #[must_use]
        pub fn add_row_data<R: serde::Serialize>(
            mut self,
            key: impl Into<String>,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            crate::definition::put(
                &mut self.def.row_data,
                key.into(),
                crate::definition::Template::Using(crate::definition::row_fn(content)),
            );
            self
        }

        /// Sets each row's `DT_RowAttr` to these texts, replacing earlier ones.
        #[must_use]
        pub fn set_row_attr<K: Into<String>, V: Into<String>>(
            mut self,
            data: impl IntoIterator<Item = (K, V)>,
        ) -> Self {
            self.def.row_attr = data
                .into_iter()
                .map(|(key, value)| (key.into(), crate::definition::Template::Text(value.into())))
                .collect();
            self
        }

        /// Adds a `DT_RowAttr` entry computed from each row.
        #[must_use]
        pub fn add_row_attr<R: serde::Serialize>(
            mut self,
            key: impl Into<String>,
            content: impl Fn(&T) -> R + Send + Sync + 'static,
        ) -> Self {
            crate::definition::put(
                &mut self.def.row_attr,
                key.into(),
                crate::definition::Template::Using(crate::definition::row_fn(content)),
            );
            self
        }

        /// Adds a value to the response, next to `draw` and `data`.
        #[must_use]
        pub fn with(mut self, key: impl Into<String>, value: impl serde::Serialize) -> Self {
            self.def.appends.insert(
                key.into(),
                serde_json::to_value(value).unwrap_or(serde_json::Value::Null),
            );
            self
        }

        /// Forbids searching and sorting these columns, instead of the configured `blacklist`.
        #[must_use]
        pub fn blacklist<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
            self.def.blacklist = Some(columns.into_iter().map(Into::into).collect());
            self
        }

        /// Allows searching and sorting only these columns, instead of the configured `whitelist`.
        #[must_use]
        pub fn whitelist(mut self, columns: crate::ColumnList) -> Self {
            self.def.whitelist = Some(columns);
            self
        }

        /// Turns smart search (`%keyword%`) on or off.
        #[must_use]
        pub fn smart(mut self, state: bool) -> Self {
            self.config.search.smart = state;
            self
        }

        /// Turns starts-with search (`keyword%`) on or off.
        #[must_use]
        pub fn starts_with_search(mut self, state: bool) -> Self {
            self.config.search.starts_with = state;
            self
        }

        /// Turns multi-term global search on or off.
        #[must_use]
        pub fn set_multi_term(mut self, state: bool) -> Self {
            self.config.search.multi_term = state;
            self
        }

        /// Uses `total` as `recordsTotal` instead of counting.
        #[must_use]
        pub fn set_total_records(mut self, total: u64) -> Self {
            self.def.total_records = Some(total);
            self
        }

        /// Skips counting all records: `recordsTotal` is the filtered count.
        #[must_use]
        pub fn skip_total_records(mut self) -> Self {
            self.def.total_records = Some(0);
            self.def.skip_total_records = true;
            self
        }

        /// Uses `total` as `recordsFiltered` instead of counting.
        #[must_use]
        pub fn set_filtered_records(mut self, total: u64) -> Self {
            self.def.filtered_records = Some(total);
            self
        }

        /// Returns every record instead of one page.
        #[must_use]
        pub fn skip_paging(mut self) -> Self {
            self.def.skip_paging = true;
            self
        }

        /// Skips the global search.
        #[must_use]
        pub fn skip_auto_filter(mut self) -> Self {
            self.def.auto_filter = false;
            self
        }

        /// Fails with [`DataTablesError::MinSearchLength`](crate::DataTablesError::MinSearchLength)
        /// when the global keyword is shorter than `length` characters.
        #[must_use]
        pub fn min_search_length(mut self, length: usize) -> Self {
            self.def.min_search_length = length;
            self
        }

        /// Ignores the configured `max_length` for this table.
        #[must_use]
        pub fn ignore_max_length(mut self) -> Self {
            self.request.set_max_length(None);
            self
        }

        /// The JSON response, with each row as an object: PHP's `toJson()` and `make(true)`.
        ///
        /// # Errors
        ///
        /// Fails when a query fails or the request is invalid, unless the `error` setting or
        /// debug mode turns the error into the response's `error` message.
        pub async fn to_json(self) -> laravel::Result<laravel::http::Response> {
            self.make(true).await
        }

        /// The JSON response: PHP's `make($mDataSupport)`. With `m_data_support` off, each row
        /// is a list of values in column order.
        ///
        /// # Errors
        ///
        /// Like [`to_json`](Self::to_json).
        pub async fn make(self, m_data_support: bool) -> laravel::Result<laravel::http::Response> {
            let config = self.config.clone();
            let output = self.output(m_data_support).await?;
            Ok(crate::definition::respond(output, &config))
        }

        /// The response body: PHP's `toArray()`.
        ///
        /// # Errors
        ///
        /// Like [`to_json`](Self::to_json).
        pub async fn to_array(self) -> laravel::Result<serde_json::Value> {
            Ok(serde_json::Value::Object(self.output(true).await?))
        }
    };
}

pub(crate) use common_methods;

/// Sets `key` in a list of templates, replacing an earlier entry.
pub(crate) fn put<T>(templates: &mut Vec<(String, Template<T>)>, key: String, template: Template<T>) {
    if let Some(entry) = templates.iter_mut().find(|(name, _)| *name == key) {
        entry.1 = template;
    } else {
        templates.push((key, template));
    }
}
