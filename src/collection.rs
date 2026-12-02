//! The collection engine: `CollectionDataTable` in the PHP package.

use std::cmp::Ordering;
use std::fmt;

use regex::RegexBuilder;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::config::{self, DataTablesConfig};
use crate::definition::{Definition, common_methods, error_output, render};
use crate::error::DataTablesError;
use crate::helper::{arr_get, extract_column_name, is_valid_column_name, natural_compare, numeric, to_php_string};
use crate::request::DataTablesRequest;

/// A DataTable over rows already in memory, such as a `Vec` of structs or of `json!` objects.
/// Searching, sorting, and paging run in Rust on the processed rows, so no column reaches SQL.
pub struct CollectionDataTable<T> {
    rows: Vec<T>,
    request: DataTablesRequest,
    config: DataTablesConfig,
    def: Definition<T>,
    columns: Vec<String>,
    offset: i64,
}

impl<T> fmt::Debug for CollectionDataTable<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CollectionDataTable")
            .field("rows", &self.rows.len())
            .field("request", &self.request)
            .finish_non_exhaustive()
    }
}

impl<T: Serialize + Send + 'static> CollectionDataTable<T> {
    /// A DataTable over `rows`.
    pub fn new(rows: Vec<T>, request: DataTablesRequest) -> Self {
        let columns = match rows.first().map(serde_json::to_value) {
            Some(Ok(Value::Object(map))) => map.keys().cloned().collect(),
            _ => Vec::new(),
        };
        Self {
            rows,
            request,
            config: config::current(),
            def: Definition::default(),
            columns,
            offset: 0,
        }
    }

    common_methods!();

    /// Adds a column computed from each row at position `order`, or at the end: PHP's
    /// `addColumn($name, $content, $order)`.
    #[must_use]
    pub fn add_column_at<R: Serialize>(
        mut self,
        name: impl Into<String>,
        content: impl Fn(&T) -> R + Send + Sync + 'static,
        order: Option<usize>,
    ) -> Self {
        let name = name.into();
        self.def.extra_columns.push(name.clone());
        self.def.append.push((name, crate::definition::row_fn(content), order));
        self
    }

    /// The rows already skipped before these ones, when you page the rows yourself: PHP's
    /// `setOffset`.
    #[must_use]
    pub fn set_offset(mut self, offset: i64) -> Self {
        self.offset = offset;
        self
    }

    async fn output(mut self, object: bool) -> laravel::Result<Map<String, Value>> {
        match self.run(object) {
            Ok(output) => Ok(output),
            Err(error) => error_output(error.into(), &self.request, self.def.total_records, &self.config),
        }
    }

    fn run(&mut self, object: bool) -> Result<Map<String, Value>, DataTablesError> {
        self.def.validate_min_length_search(&self.request)?;

        if self.def.total_records.is_none() {
            self.def.total_records = Some(self.rows.len() as u64);
        }

        let mut start = self.request.start();
        let mut processed: Vec<(usize, Value)> = Vec::with_capacity(self.rows.len());
        for (position, row) in self.rows.iter().enumerate() {
            let serialized = serde_json::to_value(row).unwrap_or(Value::Null);
            processed.push((
                position,
                self.def
                    .process_row(row, serialized, &mut start, object, &self.config)?,
            ));
        }

        self.ordering(&mut processed)?;

        if self.def.auto_filter && self.request.is_searchable() {
            self.filtering(&mut processed)?;
        }
        self.column_search(&mut processed)?;
        if self.def.filtered_records.is_none() {
            self.def.filtered_records = Some(processed.len() as u64);
        }
        if self.def.skip_total_records {
            self.def.total_records = self.def.filtered_records;
        }

        if self.request.is_paginationable() && !self.def.skip_paging {
            let offset = self.request.start() - self.offset;
            let length = self.request.length();
            let length = usize::try_from(if length > 0 { length } else { 10 }).unwrap_or(10);
            let count = processed.len() as i64;
            let offset = if offset < 0 {
                (count + offset).max(0)
            } else {
                offset.min(count)
            };
            processed = processed
                .into_iter()
                .skip(usize::try_from(offset).unwrap_or(0))
                .take(length)
                .collect();
        }

        self.revert_index_column(&mut processed, object);

        Ok(render(
            &self.request,
            self.def.total_records,
            self.def.filtered_records,
            processed.into_iter().map(|(_, value)| value).collect(),
            self.def.appends.clone(),
        ))
    }

    /// `revertIndexColumn`: numbers the rows of the page from `start`.
    fn revert_index_column(&self, processed: &mut [(usize, Value)], object: bool) {
        if !self.def.index {
            return;
        }
        let index_column = self.config.index_column.as_str();
        let mut start = self.request.start();
        for (position, data) in processed.iter_mut() {
            start += 1;
            match data {
                Value::Object(map) => {
                    let key = if object { index_column } else { "0" };
                    map.insert(key.to_owned(), Value::from(start));
                    if object {
                        for (name, content) in &self.def.edit {
                            if name == index_column {
                                map.insert(index_column.to_owned(), content(&self.rows[*position]));
                            }
                        }
                    }
                }
                Value::Array(list) => {
                    if let Some(first) = list.first_mut() {
                        *first = Value::from(start);
                    } else {
                        list.push(Value::from(start));
                    }
                }
                _ => {}
            }
        }
    }

    fn filtering(&self, processed: &mut Vec<(usize, Value)>) -> Result<(), DataTablesError> {
        let keyword = self.request.keyword();
        let terms: Vec<String> = if self.config.search.multi_term {
            keyword
                .split(' ')
                .filter(|term| !term.trim().is_empty())
                .map(str::to_owned)
                .collect()
        } else {
            vec![keyword]
        };

        let mut columns = Vec::new();
        for index in self.request.searchable_column_index() {
            if let Some(column) = self.column_name(index, false)? {
                columns.push(column);
            }
        }

        let insensitive = self.config.search.case_insensitive;
        for term in terms {
            let term = if insensitive { term.to_lowercase() } else { term };
            processed.retain(|(_, data)| {
                columns.iter().any(|column| {
                    let value = match arr_get(data, column) {
                        Some(Value::Bool(flag)) => if *flag { "1" } else { "0" }.to_owned(),
                        Some(value @ (Value::String(_) | Value::Number(_))) => to_php_string(value),
                        _ => return false,
                    };
                    let value = if insensitive { value.to_lowercase() } else { value };
                    value.contains(&term)
                })
            });
        }
        Ok(())
    }

    fn column_search(&self, processed: &mut Vec<(usize, Value)>) -> Result<(), DataTablesError> {
        let insensitive = self.config.search.case_insensitive;
        for index in 0..self.request.columns().len() {
            let Some(column) = self.column_name(index, false)? else {
                continue;
            };
            if !self.request.is_column_searchable(index, true) || self.def.is_blacklisted(&column, &self.config) {
                continue;
            }
            let keyword = self.request.column_keyword(index);
            let regex = if self.request.is_regex(index) {
                RegexBuilder::new(&keyword).case_insensitive(insensitive).build().ok()
            } else {
                None
            };
            let is_regex = self.request.is_regex(index);
            processed.retain(|(_, data)| {
                let value = arr_get(data, &column).map(to_php_string).unwrap_or_default();
                if is_regex {
                    return regex.as_ref().is_some_and(|regex| regex.is_match(&value));
                }
                if insensitive {
                    value.to_lowercase().contains(&keyword.to_lowercase())
                } else {
                    value.contains(&keyword)
                }
            });
        }
        Ok(())
    }

    fn ordering(&self, processed: &mut [(usize, Value)]) -> Result<(), DataTablesError> {
        let mut criteria = Vec::new();
        for (index, direction) in self.request.orderable_columns() {
            criteria.push((self.column_name(index, false)?, direction == "desc"));
        }
        if criteria.is_empty() {
            return Ok(());
        }
        let insensitive = self.config.search.case_insensitive;
        processed.sort_by(|(_, a), (_, b)| {
            for (column, descending) in &criteria {
                let (first, second) = if *descending { (b, a) } else { (a, b) };
                let first = column.as_deref().and_then(|column| arr_get(first, column));
                let second = column.as_deref().and_then(|column| arr_get(second, column));
                let ordering = match (first.and_then(numeric), second.and_then(numeric)) {
                    (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                    _ => natural_compare(
                        &first.map(to_php_string).unwrap_or_default(),
                        &second.map(to_php_string).unwrap_or_default(),
                        insensitive,
                    ),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            Ordering::Equal
        });
        Ok(())
    }

    /// `getColumnName`, with the columns of the first row for positions.
    fn column_name(&self, index: usize, wants_alias: bool) -> Result<Option<String>, DataTablesError> {
        let Some(mut column) = self.request.column_name(index) else {
            return Ok(None);
        };
        if !is_valid_column_name(&column) {
            return Err(DataTablesError::InvalidColumnName(column));
        }
        if column.parse::<f64>().is_ok() {
            column = match self.columns.get(index) {
                Some(name) if name != "*" && !self.def.extra_columns.contains(name) => name.clone(),
                _ => "id".to_owned(),
            };
        }
        if column.to_uppercase().contains(" AS ") {
            column = extract_column_name(&column, wants_alias);
        }
        Ok(Some(column))
    }
}
