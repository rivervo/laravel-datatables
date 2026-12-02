//! The entry point: the `DataTables` class and facade in the PHP package.

use laravel::db::{Builder, FromRow};
use laravel::model::Model;
use serde::Serialize;

use crate::collection::CollectionDataTable;
use crate::query::QueryDataTable;
use crate::request::{DataTablesRequest, IntoDataTablesRequest};

/// Builds a DataTable from a model query, a table query, or rows in memory:
///
/// ```ignore
/// use laravel_datatables::DataTables;
///
/// pub async fn index(request: Request) -> laravel::Result<Response> {
///     DataTables::of(User::query(), &request)?
///         .add_column("action", |user: &User| format!("<a href=\"/users/{}\">Edit</a>", user.id))
///         .raw_columns(["action"])
///         .to_json()
///         .await
/// }
/// ```
#[derive(Debug, Clone, Copy, Default)]
pub struct DataTables;

/// A source [`DataTables::of`] picks an engine for: a model query or a `Vec` of rows.
pub trait DataTableSource {
    /// The engine.
    type Engine;

    /// The DataTable over this source.
    fn into_engine(self, request: DataTablesRequest) -> Self::Engine;
}

impl<M: Model + Serialize> DataTableSource for Builder<M> {
    type Engine = QueryDataTable<M, M>;

    fn into_engine(self, request: DataTablesRequest) -> Self::Engine {
        QueryDataTable::eloquent(self, request)
    }
}

impl<T: Serialize + Send + 'static> DataTableSource for Vec<T> {
    type Engine = CollectionDataTable<T>;

    fn into_engine(self, request: DataTablesRequest) -> Self::Engine {
        CollectionDataTable::new(self, request)
    }
}

impl DataTables {
    /// The DataTable for `source`, picking the engine like PHP's `DataTables::of`: the
    /// eloquent engine for a model query, the collection engine for a `Vec`.
    ///
    /// # Errors
    ///
    /// Fails like [`Request::parse`](laravel::http::Request::parse) when the input can't be read.
    pub fn of<S: DataTableSource>(source: S, request: impl IntoDataTablesRequest) -> laravel::Result<S::Engine> {
        Ok(source.into_engine(request.into_datatables_request()?))
    }

    /// The eloquent engine, for a model query such as `User::query()`.
    ///
    /// # Errors
    ///
    /// Like [`of`](Self::of).
    pub fn eloquent<M: Model + Serialize>(
        query: Builder<M>,
        request: impl IntoDataTablesRequest,
    ) -> laravel::Result<QueryDataTable<M, M>> {
        Ok(QueryDataTable::eloquent(query, request.into_datatables_request()?))
    }

    /// The query engine, for a table query such as `db::table("users")`, read as `T`. List the
    /// columns that may be searched and sorted with [`columns`](QueryDataTable::columns).
    ///
    /// # Errors
    ///
    /// Like [`of`](Self::of).
    pub fn query<T: FromRow + Serialize + Send + 'static>(
        query: Builder,
        request: impl IntoDataTablesRequest,
    ) -> laravel::Result<QueryDataTable<(), T>> {
        Ok(QueryDataTable::new(query, request.into_datatables_request()?))
    }

    /// The collection engine, for rows already in memory.
    ///
    /// # Errors
    ///
    /// Like [`of`](Self::of).
    pub fn collection<T: Serialize + Send + 'static>(
        rows: Vec<T>,
        request: impl IntoDataTablesRequest,
    ) -> laravel::Result<CollectionDataTable<T>> {
        Ok(CollectionDataTable::new(rows, request.into_datatables_request()?))
    }
}
