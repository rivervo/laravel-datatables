//! The query engines: `QueryDataTable` and `EloquentDataTable` in the PHP package.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;
use std::sync::Arc;

use laravel::db::{self, Builder, Condition, Direction, FromRow, col};
use laravel::model::Model;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::config::{self, DataTablesConfig};
use crate::definition::{Definition, common_methods, error_output, render};
use crate::error::DataTablesError;
use crate::helper::{extract_column_name, is_valid_column_name, wildcard_like_string};
use crate::request::DataTablesRequest;

type FilterFn = Arc<dyn Fn(&str) -> Condition + Send + Sync>;
type OrderFn<M> = Arc<dyn Fn(Builder<M>, Direction) -> Builder<M> + Send + Sync>;
type QueryFn<M> = Box<dyn FnOnce(Builder<M>) -> Builder<M> + Send>;
type Rows<T> = Pin<Box<dyn Future<Output = laravel::Result<Vec<T>>> + Send>>;
type FetchFn<M, T> = fn(&Builder<M>) -> Rows<T>;

/// A DataTable over a database query. Rows are read as `T`, which is the model for a model
/// query ([`DataTables::eloquent`](crate::DataTables::eloquent)) or a
/// [`FromRow`] struct for a table query ([`DataTables::query`](crate::DataTables::query)).
///
/// Only allowed columns reach SQL: a model's own columns, and the ones you list with
/// [`columns`](Self::columns). Columns the request names that aren't allowed are neither
/// searched nor sorted. Every column is quoted as an identifier, and keywords are bound
/// parameters.
pub struct QueryDataTable<M, T> {
    query: Builder<M>,
    request: DataTablesRequest,
    config: DataTablesConfig,
    def: Definition<T>,
    allowed: Vec<String>,
    declared: Vec<String>,
    table: Option<String>,
    key: String,
    filters: HashMap<String, FilterFn>,
    orders: HashMap<String, OrderFn<M>>,
    filter_callback: Option<QueryFn<M>>,
    order_callback: Option<QueryFn<M>>,
    fetch: FetchFn<M, T>,
    _row: PhantomData<fn() -> T>,
}

impl<M, T> fmt::Debug for QueryDataTable<M, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("QueryDataTable")
            .field("query", &self.query)
            .field("request", &self.request)
            .field("allowed", &self.allowed)
            .finish_non_exhaustive()
    }
}

impl<M: Model + Serialize> QueryDataTable<M, M> {
    /// A DataTable over a model query, such as `User::query()`. The model's columns may be
    /// searched and sorted.
    pub fn eloquent(query: Builder<M>, request: DataTablesRequest) -> Self {
        let mut table = Self::build(query, request, |query| Box::pin(query.get()));
        table.allowed = M::META.columns.iter().map(|field| field.name.to_owned()).collect();
        table.table = Some(M::META.table.to_owned());
        table.key = M::META.key.name().to_owned();
        table
    }
}

impl<T: FromRow + Serialize + Send + 'static> QueryDataTable<(), T> {
    /// A DataTable over a table query, such as `db::table("users")`, read as `T`. No column
    /// may be searched or sorted until you list it with [`columns`](Self::columns).
    pub fn new(query: Builder, request: DataTablesRequest) -> Self {
        Self::build(query, request, |query| Box::pin(query.get::<T>()))
    }
}

impl<M, T> QueryDataTable<M, T>
where
    M: Send + 'static,
    T: Serialize + Send + 'static,
{
    fn build(query: Builder<M>, request: DataTablesRequest, fetch: FetchFn<M, T>) -> Self {
        Self {
            query,
            request,
            config: config::current(),
            def: Definition::default(),
            allowed: Vec::new(),
            declared: Vec::new(),
            table: None,
            key: "id".to_owned(),
            filters: HashMap::new(),
            orders: HashMap::new(),
            filter_callback: None,
            order_callback: None,
            fetch,
            _row: PhantomData,
        }
    }

    common_methods!();

    /// Allows these columns to be searched and sorted, such as the selected columns of a table
    /// query or the joined columns of a model query (`posts.title`). The list also names the
    /// columns of a `make(false)` table, whose requests send column positions.
    #[must_use]
    pub fn columns<S: Into<String>>(mut self, columns: impl IntoIterator<Item = S>) -> Self {
        for column in columns {
            let column = column.into();
            if !self.allowed.contains(&column) {
                self.allowed.push(column.clone());
            }
            self.declared.push(column);
        }
        self
    }

    /// Adds a column computed from each row at position `order`, or at the end: PHP's
    /// `addColumn($name, $content, $order)`. The column can't be searched or sorted.
    #[must_use]
    pub fn add_column_at<R: Serialize>(
        mut self,
        name: impl Into<String>,
        content: impl Fn(&T) -> R + Send + Sync + 'static,
        order: Option<usize>,
    ) -> Self {
        let name = name.into();
        self.def.push_to_blacklist(&name, &self.config);
        self.def.extra_columns.push(name.clone());
        self.def.append.push((name, crate::definition::row_fn(content), order));
        self
    }

    /// Searches `column` with your own condition, for both the global and the column search:
    /// PHP's `filterColumn($column, fn ($query, $keyword) => ...)`. The column needn't be
    /// allowed, since only your condition reaches SQL.
    #[must_use]
    pub fn filter_column(
        mut self,
        column: impl Into<String>,
        condition: impl Fn(&str) -> Condition + Send + Sync + 'static,
    ) -> Self {
        self.filters.insert(column.into(), Arc::new(condition));
        self
    }

    /// Sorts by `column` your own way: PHP's `orderColumn($column, fn ($query, $direction) => ...)`.
    #[must_use]
    pub fn order_column(
        mut self,
        column: impl Into<String>,
        order: impl Fn(Builder<M>, Direction) -> Builder<M> + Send + Sync + 'static,
    ) -> Self {
        self.orders.insert(column.into(), Arc::new(order));
        self
    }

    /// Adds your own conditions to the query. Unless `global_search` is set, the global search
    /// is skipped: PHP's `filter($callback, $globalSearch)`.
    #[must_use]
    pub fn filter(
        mut self,
        callback: impl FnOnce(Builder<M>) -> Builder<M> + Send + 'static,
        global_search: bool,
    ) -> Self {
        self.def.auto_filter = global_search;
        self.filter_callback = Some(Box::new(callback));
        self
    }

    /// Sorts the query yourself instead of by the request's order: PHP's `order($callback)`.
    #[must_use]
    pub fn order(mut self, callback: impl FnOnce(Builder<M>) -> Builder<M> + Send + 'static) -> Self {
        self.order_callback = Some(Box::new(callback));
        self
    }

    /// The query as it stands.
    pub fn query(&self) -> &Builder<M> {
        &self.query
    }

    async fn output(mut self, object: bool) -> laravel::Result<Map<String, Value>> {
        match self.run(object).await {
            Ok(output) => Ok(output),
            Err(error) => error_output(error, &self.request, self.def.total_records, &self.config),
        }
    }

    async fn run(&mut self, object: bool) -> laravel::Result<Map<String, Value>> {
        self.def.validate_min_length_search(&self.request)?;

        if self.def.total_records.is_none() {
            self.def.total_records = Some(self.query.count().await?);
        }
        self.filter_records().await?;
        self.ordering()?;
        self.paginate();

        let rows: Vec<T> = (self.fetch)(&self.query).await?;
        let mut start = self.request.start();
        let mut data = Vec::with_capacity(rows.len());
        for row in &rows {
            let serialized = serde_json::to_value(row)?;
            data.push(
                self.def
                    .process_row(row, serialized, &mut start, object, &self.config)?,
            );
        }

        let mut appends = self.def.appends.clone();
        appends.insert("disableOrdering".to_owned(), Value::Bool(false));

        Ok(render(
            &self.request,
            self.def.total_records,
            self.def.filtered_records,
            data,
            appends,
        ))
    }

    fn apply(&mut self, change: impl FnOnce(Builder<M>) -> Builder<M>) {
        let query = self.query.clone();
        self.query = change(query);
    }

    async fn filter_records(&mut self) -> laravel::Result<()> {
        let mut modified = false;

        if self.def.auto_filter && self.request.is_searchable() {
            modified |= self.filtering()?;
        }

        if let Some(callback) = self.filter_callback.take() {
            self.apply(callback);
            modified = true;
        }

        modified |= self.column_search()?;

        if !self.def.skip_total_records && !modified {
            if self.def.filtered_records.is_none() {
                self.def.filtered_records = self.def.total_records;
            }
        } else {
            if self.def.filtered_records.is_none() {
                self.def.filtered_records = Some(self.query.count().await?);
            }
            if self.def.skip_total_records {
                self.def.total_records = self.def.filtered_records;
            }
        }
        Ok(())
    }

    /// The global search: every term (or the whole keyword) must match a searchable column.
    fn filtering(&mut self) -> Result<bool, DataTablesError> {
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

        let mut modified = false;
        for term in terms {
            let mut conditions = Vec::new();
            for index in self.request.searchable_column_index() {
                let Some(column) = self.column_name(index, false)? else {
                    continue;
                };
                if column.is_empty() || column == "0" {
                    continue;
                }
                if let Some(filter) = self.filters.get(&column) {
                    conditions.push(filter(&term));
                } else if let Some(column) = self.sql_column(&column) {
                    conditions.push(self.search_condition(&column, &term));
                }
            }
            if !conditions.is_empty() {
                self.apply(|query| query.filter(db::any(conditions)));
                modified = true;
            }
        }
        Ok(modified)
    }

    fn column_search(&mut self) -> Result<bool, DataTablesError> {
        let mut modified = false;
        for index in 0..self.request.columns().len() {
            let Some(column) = self.column_name(index, false)? else {
                continue;
            };
            if !self.request.is_column_searchable(index, true) {
                continue;
            }
            let keyword = self.request.column_keyword(index);
            let condition = if let Some(filter) = self.filters.get(&column) {
                filter(&keyword)
            } else if let Some(column) = self.sql_column(&column) {
                if self.request.is_regex(index) {
                    return Err(DataTablesError::RegexNotSupported);
                }
                self.search_condition(&column, &keyword)
            } else {
                continue;
            };
            self.apply(|query| query.filter(condition));
            modified = true;
        }
        Ok(modified)
    }

    /// `compileQuerySearch`: `column LIKE keyword`, ignoring case when `case_insensitive` is on.
    fn search_condition(&self, column: &str, keyword: &str) -> Condition {
        let keyword = self.prepare_keyword(keyword);
        if self.config.search.case_insensitive {
            col(column).like(keyword)
        } else {
            col(column).like_case_sensitive(keyword)
        }
    }

    /// `prepareKeyword`.
    fn prepare_keyword(&self, keyword: &str) -> String {
        let search = &self.config.search;
        let mut keyword = if search.case_insensitive {
            keyword.to_lowercase()
        } else {
            keyword.to_owned()
        };
        if search.starts_with {
            return format!("{keyword}%");
        }
        if search.use_wildcards {
            keyword = wildcard_like_string(&keyword);
        }
        if search.smart {
            keyword = format!("%{keyword}%");
        }
        keyword
    }

    fn ordering(&mut self) -> Result<(), DataTablesError> {
        if let Some(callback) = self.order_callback.take() {
            self.apply(callback);
            return Ok(());
        }

        for (index, direction) in self.request.orderable_columns() {
            let Some(column) = self.column_name(index, true)? else {
                continue;
            };
            let direction = if direction == "asc" {
                Direction::Asc
            } else {
                Direction::Desc
            };
            if let Some(order) = self.orders.get(&column).cloned() {
                self.apply(|query| order(query, direction));
            } else if let Some(column) = self.sql_column(&column) {
                self.apply(|query| query.order_by(col(column).order(direction)));
            }
        }
        Ok(())
    }

    fn paginate(&mut self) {
        if self.request.is_paginationable() && !self.def.skip_paging {
            let start = u64::try_from(self.request.start()).unwrap_or(0);
            let length = self.request.length();
            let limit = if length > 0 { length.unsigned_abs() } else { 10 };
            self.apply(|query| query.offset(start).limit(limit));
        }
    }

    /// `getColumnName`: the requested name, checked, or the column at its position.
    fn column_name(&self, index: usize, wants_alias: bool) -> Result<Option<String>, DataTablesError> {
        let Some(column) = self.request.column_name(index) else {
            return Ok(None);
        };
        if !is_valid_column_name(&column) {
            return Err(DataTablesError::InvalidColumnName(column));
        }
        let mut column = column;
        if column.parse::<f64>().is_ok() {
            column = self.column_name_by_index(index);
        }
        if column.to_uppercase().contains(" AS ") {
            column = extract_column_name(&column, wants_alias);
        }
        Ok(Some(column))
    }

    fn column_name_by_index(&self, index: usize) -> String {
        let name = match self.declared.get(index) {
            Some(name) if name != "*" => name.clone(),
            _ => self.key.clone(),
        };
        if self.def.extra_columns.contains(&name) {
            self.key.clone()
        } else {
            name
        }
    }

    /// The column as it may reach SQL, prefixed with the model's table, or `None` when it
    /// isn't allowed or is blacklisted.
    fn sql_column(&self, column: &str) -> Option<String> {
        if self.def.is_blacklisted(column, &self.config) || !self.is_allowed(column) {
            return None;
        }
        if column.contains('.') {
            return Some(column.to_owned());
        }
        Some(match &self.table {
            Some(table) => format!("{table}.{column}"),
            None => column.to_owned(),
        })
    }

    fn is_allowed(&self, column: &str) -> bool {
        if self.allowed.iter().any(|allowed| allowed == column) {
            return true;
        }
        match (column.split_once('.'), &self.table) {
            (Some((table, name)), Some(own)) if table == own && !name.contains('.') => {
                self.allowed.iter().any(|allowed| allowed == name)
            }
            _ => false,
        }
    }
}
