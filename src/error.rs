//! The errors a DataTables request can end with.

use laravel::errors::Status;

/// A DataTables request couldn't be answered. With the default configuration these become the
/// response's `error` message in debug mode, like the PHP package's exceptions.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Status)]
pub enum DataTablesError {
    /// A requested column name has characters that can't be part of a column, PHP's
    /// `InvalidArgumentException`.
    #[error("Invalid column name: \"{0}\".")]
    #[status(400)]
    InvalidColumnName(String),

    /// The global search keyword is shorter than [`min_search_length`](crate::QueryDataTable::min_search_length).
    #[error("Please enter at least {0} characters to search.")]
    #[status(400)]
    MinSearchLength(usize),

    /// A column search asks for a regular expression, which only the collection engine supports
    /// in this version.
    #[error("Regular expression column search is not supported by the query engines yet.")]
    #[status(400)]
    RegexNotSupported,

    /// A row template holds Blade syntax, which this version doesn't render.
    #[error("Blade templates are not supported yet: \"{0}\". Use a closure instead.")]
    #[status(500)]
    TemplateNotSupported(String),
}
