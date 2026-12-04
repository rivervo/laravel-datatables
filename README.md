# DataTables for Laravel Rust

`laravel-datatables` is a port of [yajra/laravel-datatables](https://github.com/yajra/laravel-datatables) (`yajra/laravel-datatables-oracle` on Packagist) to [Laravel Rust](https://crates.io/crates/laravel-rust). It is the server side of [jQuery DataTables](https://datatables.net): it reads the request DataTables sends (`draw`, `start`, `length`, `search`, `order`, `columns`), searches, sorts, and pages a model query, a table query, or rows in memory, and answers with the JSON DataTables expects.

> [!NOTE]
> This is a community port maintained by [Rivervo](https://github.com/rivervo). It is not an official package of Arjay Angeles or the yajra/laravel-datatables project. Version 0.1 follows yajra/laravel-datatables **v13.3.2** for the core API: the same request format, response, settings, and search behaviour, with Rust naming. The rest is listed under [Not yet ported](#not-yet-ported-planned-for-a-later-release). All credit for the design goes to Arjay Angeles and the package's contributors.

- [Installation](#installation)
- [Usage](#usage)
- [Searching](#searching)
- [Sorting and paging](#sorting-and-paging)
- [Columns](#columns)
- [Row variables and extra data](#row-variables-and-extra-data)
- [Counting](#counting)
- [Which columns reach SQL](#which-columns-reach-sql)
- [Configuration](#configuration)
- [Errors](#errors)
- [Testing](#testing)
- [Differences from PHP](#differences-from-php)
- [Not yet ported (planned for a later release)](#not-yet-ported-planned-for-a-later-release)
- [License](#license)

## Installation

Add the crate to your application:

```shell
cargo add laravel-datatables
```

Register the service provider in `src/app.rs`. It adds the `datatables` configuration section with the PHP package's defaults:

```rust
use laravel_datatables::DataTablesServiceProvider;

Application::configure()
    .with_providers(|providers| {
        providers.add(DataTablesServiceProvider);
    })
```

The package has no tables, so there's nothing to migrate. It reads one environment variable, `DATATABLES_ERROR`, described under [Errors](#errors).

## Usage

`DataTables::of` picks the engine for its source, like PHP's `DataTables::of`: the eloquent engine for a model query, the collection engine for a `Vec`. Each engine reads the DataTables parameters from the request and `to_json()` answers with the response:

```rust
use laravel::http::{Request, Response};
use laravel_datatables::DataTables;

// GET /users/data
pub async fn data(request: Request) -> laravel::Result<Response> {
    DataTables::of(User::query(), &request)?
        .add_column("action", |user: &User| format!("<a href=\"/users/{}/edit\">Edit</a>", user.id))
        .to_json()
        .await
}
```

```json
{
    "draw": 1,
    "recordsTotal": 57,
    "recordsFiltered": 57,
    "data": [{ "id": 1, "name": "Taylor", "email": "taylor@laravel.com", "action": "<a href=\"/users/1/edit\">Edit</a>" }],
    "disableOrdering": false
}
```

The engines, as in PHP:

| Engine | Built with | Rows |
|---|---|---|
| eloquent | `DataTables::of(User::query(), &request)` or `DataTables::eloquent(...)` | the models, serialized |
| query | `DataTables::query::<Row>(db::table("users").select([...]), &request)` | `Row`, a `#[derive(db::FromRow, Serialize)]` struct |
| collection | `DataTables::of(rows, &request)` or `DataTables::collection(...)` | any `Serialize` value, such as a struct or `json!` object |

`to_json()` is PHP's `toJson()` and `make(true)`. `make(false)` answers with each row as a list of values in column order, for tables whose columns have no `data` names. `to_array()` returns the response body as a `serde_json::Value`.

DataTables sends `GET` requests by default, and the parameters are read from the query string. For `ajax: { type: 'POST' }`, read the body first with `request.load_input().await?`; body values take precedence, as in PHP's `$request->input()`.

## Searching

The global search (`search[value]`) matches rows where any searchable column contains the keyword. With `multi_term` on (the default), the keyword is split on spaces and every term must match. Column searches (`columns[i][search][value]`) must all match too. Columns sent with `searchable: false` are skipped.

How a keyword becomes a `LIKE` pattern follows the `search` settings: `smart` wraps it in `%`, `starts_with` makes it `keyword%`, `use_wildcards` puts `%` between every character, and `case_insensitive` ignores case. You may also switch them per table with `smart(bool)`, `starts_with_search(bool)`, and `set_multi_term(bool)`.

To search a column your own way, such as an added column or a full name, give it a condition. It is used for both the global search (ORed with the other columns) and the column's own search:

```rust
use laravel::db::col;

DataTables::of(User::query(), &request)?
    .add_column("full_name", |user: &User| format!("{} {}", user.first_name, user.last_name))
    .filter_column("full_name", |keyword| {
        col("first_name").contains(keyword) | col("last_name").contains(keyword)
    })
```

`filter(|query| ..., global_search)` adds your own conditions to the query; unless `global_search` is `true`, the global search is then skipped. `skip_auto_filter()` skips it too. `min_search_length(3)` rejects shorter global keywords.

The collection engine searches the processed rows in Rust: the global search with `contains`, a column search with `contains` or, when the request sets `columns[i][search][regex]`, a regular expression.

## Sorting and paging

Rows are sorted by the request's `order[i][column]` and `order[i][dir]`, skipping columns sent with `orderable: false`. To sort a column your own way:

```rust
use laravel::db::{Direction, col};

DataTables::of(User::query(), &request)?
    .order_column("full_name", |query, direction| {
        query.order_by(col("last_name").order(direction)).order_by(col("first_name").order(direction))
    })
```

`order(|query| ...)` replaces the request's sorting altogether. The collection engine sorts in Rust: numbers as numbers, everything else in natural order (`strnatcmp`, or `strnatcasecmp` when `case_insensitive` is on).

A page starts at `start` and holds `length` rows; a `length` of `-1` returns every row. The `max_length` setting caps the page, `-1` included, unless you call `ignore_max_length()`. `skip_paging()` returns every row.

## Columns

| Method | Effect |
|---|---|
| `add_column(name, \|row\| ...)` | adds a column computed from each row; added columns can't be searched or sorted |
| `add_column_at(name, \|row\| ..., Some(position))` | adds it at a position |
| `edit_column(name, \|row\| ...)` | replaces a column's value, or a value at a dot path such as `profile.city` |
| `remove_column([names])` | removes columns from the response, on top of the `excess` setting |
| `only([names])` | keeps only these columns (and the row variables) |
| `add_index_column()` | adds `DT_RowIndex`, the row's number counting from `start + 1` |
| `raw_columns([names])` | columns that may hold HTML, replacing the `raw` setting |
| `merge_raw_columns([names])` | the same, added to the `raw` setting (PHP's `rawColumns($columns, true)`) |
| `escape_columns(ColumnList::Only(...))` | escapes only these columns |

Every string in the response is HTML-escaped (`&`, `<`, `>`, `"`, `'`, as Laravel's `e()` does) unless its column is raw. The default `raw` list holds `action`, as in PHP. Closures receive the row: the model for the eloquent engine, your `FromRow` struct for the query engine, and your value for the collection engine. A closure may return any `Serialize` value.

## Row variables and extra data

```rust
DataTables::of(User::query(), &request)?
    .set_row_id("id")                                       // the `id` column's value
    .set_row_class_using(|user: &User| if user.active { "active" } else { "" })
    .set_row_data([("source", "users")])
    .add_row_data("email", |user: &User| user.email.clone())
    .add_row_attr("title", |user: &User| user.name.clone())
    .with("summary", json!({ "active": 42 }))
```

`set_row_id` and `set_row_class` take a column name, whose value is used when the row has it, or a fixed text; `set_row_id_using` and `set_row_class_using` take a closure. `set_row_data`/`set_row_attr` set fixed texts, and `add_row_data`/`add_row_attr` add values computed from each row. `with(key, value)` adds a value next to `draw` and `data`.

## Counting

`recordsTotal` counts the query before any search, and `recordsFiltered` after it; when nothing is searched, the second count is skipped. `set_total_records(n)` and `set_filtered_records(n)` use your numbers instead. `skip_total_records()` skips the first count and reports the filtered count as the total.

## Which columns reach SQL

A DataTables request names columns, so the column names come from the browser. They only reach SQL when they pass all of these checks:

1. **The name is checked** like in PHP: after removing `[...]` parts, it may hold only letters, digits, `_`, `.`, `-`, `>`, and spaces. Any other name fails the request with `Invalid column name`.
2. **The column is allowed.** For a model query, the model's own columns are allowed, with or without the table (`name` or `users.name`); list others, such as joined columns, with `columns(["posts.title"])`. **A table query allows no column until you list it** with `columns([...])`. A column that isn't allowed is neither searched nor sorted.
3. **The column isn't blacklisted** (`password` and `remember_token` by default) and is in the whitelist (every column by default).

Allowed columns are then quoted as identifiers by the query builder, and keywords are always bound parameters. A column with a `filter_column` or `order_column` callback is handled by your callback, so only your condition reaches SQL.

## Configuration

The settings are those of `config/datatables.php`. Change them in your application's `with_config` callback:

```rust
use laravel_datatables::DataTablesConfig;

Application::configure()
    .with_config(|config, _| {
        let datatables = config.section_mut::<DataTablesConfig>();
        datatables.search.case_insensitive = false;
        datatables.max_length = Some(100);
    })
```

| Setting | Default | Meaning |
|---|---|---|
| `search.smart` | `true` | `column LIKE "%keyword%"` |
| `search.multi_term` | `true` | split the global keyword on spaces |
| `search.case_insensitive` | `true` | ignore case |
| `search.use_wildcards` | `false` | `column LIKE "%k%e%y%"` |
| `search.starts_with` | `false` | `column LIKE "keyword%"` |
| `index_column` | `DT_RowIndex` | the name of the index column |
| `max_length` | `None` | the largest page |
| `error` | `DATATABLES_ERROR` | see [Errors](#errors) |
| `columns.excess` | `rn`, `row_num` | removed from the response |
| `columns.escape` | `ColumnList::All` | escaped columns |
| `columns.raw` | `action` | columns that may hold HTML |
| `columns.blacklist` | `password`, `remember_token` | never searched or sorted |
| `columns.whitelist` | `ColumnList::All` | the only columns searched or sorted |
| `json.header` | none | headers added to the response |
| `json.options` | `0` | `JSON_PRETTY_PRINT` (`128`) pretty-prints the response |

## Errors

When a request fails, such as with an invalid column name or a failing query, the `error` setting (`DATATABLES_ERROR`) decides what happens, as in PHP:

- unset: with `APP_DEBUG` on, the response is the usual JSON with no rows and `"error": "Exception Message:\n\n<message>"`; otherwise the error is returned, and Laravel renders it.
- `throw`: the error is always returned.
- any other text: the response carries that text as `error`, for DataTables to show.

The errors are `DataTablesError` values: `InvalidColumnName` and `MinSearchLength` (`400`), `RegexNotSupported` (`400`), and `TemplateNotSupported` (`500`). With `APP_DEBUG` on, every response also carries the request's `input`, as in PHP.

## Testing

`DataTablesRequest::new(input)` builds the DataTables request from a JSON map, so you can test a table without an HTTP request:

```rust
let output = DataTables::of(User::query(), DataTablesRequest::new(input))?.to_array().await?;
```

This package's own tests port the PHP test suite where it maps, run against SQLite, and include the SQL injection checks above:

```shell
cargo test
```

## Differences from PHP

- **The request is passed in**, as `&request` (or a `DataTablesRequest`), since Rust has no global `request()`.
- **Table queries search and sort only the columns you list** with `columns([...])`. PHP searches any column name that passes its character check; Rust can't read a table query's columns, so the port allows none by default rather than trusting the request. Model queries allow the model's columns.
- **`filter_column` takes a closure that returns a `Condition`** (PHP: a closure that changes a query), so the same condition can be ORed into the global search. **`order_column` takes a closure** `(query, direction)`; PHP's raw SQL strings are not ported yet.
- **Case-sensitive search** (`case_insensitive` off) uses the query builder's `like_case_sensitive`, which tells case apart on every database. PHP's plain `LIKE` follows the column's collation, so on MySQL and SQLite it usually ignores case anyway. Case-insensitive search uses the query builder's `like` (`ILIKE` on PostgreSQL) rather than `LOWER(column) LIKE ?`, with the same results.
- **Text templates** (`set_row_id("id")`, `set_row_data(...)`) use the column's value when the row has one, else the text as it is. Blade templates are not rendered: text with `{{` or `{!!` fails with `TemplateNotSupported`. Closures replace Blade for computed values.
- **Counting** uses the query builder's `count()` rather than PHP's `select '1' as row_count` subquery.
- **A table query's column positions** (`make(false)` tables) map to the columns you list; PHP maps them to the query's select list.
- **`add_column` adds the column to the blacklist without dropping configured entries.** PHP's `array_replace_recursive` replaced the first blacklisted entry (by default `password`) with the added column; the port keeps both. `raw_columns([])` empties the raw list, where PHP kept the configured one.
- **Collection index-column edits** receive the original row; PHP passed the processed array.
- **`json.options`**: only `JSON_PRETTY_PRINT` changes the output, and slashes and Unicode are never escaped (as with PHP's `JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE`).
- **Error status and messages**: an invalid column name is a `400` when returned (PHP: an uncaught `InvalidArgumentException`, `500`), and the `error` message is not passed through translations.

## Not yet ported (planned for a later release)

- Regular-expression column search on the query and eloquent engines (driver-specific `REGEXP` / `~*` SQL); it fails with `RegexNotSupported` for now. The collection engine supports it.
- Relationship columns on the eloquent engine (`posts.title` resolved through the model's relations with automatic joins, `belongsTo`/`hasMany`/`morphTo` and deep relations).
- Blade and view templates as column content (`addColumn('action', 'users.action')`, `[$view, $data]`), `formatColumn` and `Formatter`.
- `orderColumn` / `orderColumns` with raw SQL and bindings, `orderByNullsLast` and the `nulls_last_sql` setting, the `limit` callback.
- `editOnlySelectedColumns`, `makeHidden`, `makeVisible`, `ignoreGetters`, `processWith`.
- SearchPanes, ColumnControl search, and Laravel Scout (Algolia, Meilisearch) search.
- `withQuery` (extra data computed from the filtered query) and `with([...])` with an array.
- The debug output's `queries` log.
- The paginator and API resource engines, Fractal transformers, `setLogger`.
- The `engines`/`builders` settings for custom engines, macros, and the `callback` setting with the `toJsonScript` HTML-builder helper.
- `filter` and `order` callbacks on the collection engine.
- PHP's handling of complex count queries (`union`, `having`, `distinct`, `group by`) with `keepSelectBindings` and `ignoreSelectInCountQuery`.

## License

DataTables for Laravel Rust is open-sourced software licensed under the [MIT license](LICENSE.md). yajra/laravel-datatables is © Arjay Angeles.
