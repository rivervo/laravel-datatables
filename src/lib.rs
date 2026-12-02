//! The server side of [jQuery DataTables](https://datatables.net) for Laravel Rust: read a
//! DataTables request, search, sort, and page a model query, a table query, or rows in memory,
//! and answer with the JSON DataTables expects.
//!
//! A community port of [yajra/laravel-datatables](https://github.com/yajra/laravel-datatables)
//! by Rivervo, following its version 13.3.2. See the README for installation and usage.

mod collection;
mod config;
mod data_tables;
mod definition;
mod error;
mod helper;
mod provider;
mod query;
mod request;

pub use collection::CollectionDataTable;
pub use config::{ColumnList, ColumnsConfig, DataTablesConfig, JSON_PRETTY_PRINT, JsonConfig, SearchConfig};
pub use data_tables::{DataTableSource, DataTables};
pub use error::DataTablesError;
pub use helper::escape;
pub use provider::DataTablesServiceProvider;
pub use query::QueryDataTable;
pub use request::{DataTablesRequest, IntoDataTablesRequest};
