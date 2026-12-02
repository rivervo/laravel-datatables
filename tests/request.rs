//! A port of the PHP package's `tests/Unit/RequestTest.php` and `tests/Unit/HelperTest.php`.

use laravel_datatables::{DataTablesRequest, escape};
use serde_json::{Value, json};

fn request(value: Value) -> DataTablesRequest {
    let Value::Object(map) = value else { panic!() };
    DataTablesRequest::new(map)
}

#[test]
fn it_can_get_orderable_columns() {
    let request = request(json!({
        "columns": [
            { "data": "name", "orderable": "true" },
            { "data": "email", "orderable": "false" },
            { "data": "id", "orderable": true },
        ],
        "order": [
            { "column": "0", "dir": "ASC" },
            { "column": 1, "dir": "asc" },
            { "column": 2, "dir": "bogus" },
        ],
    }));

    assert!(request.is_orderable());
    assert_eq!(request.orderable_columns(), [(0, "asc"), (2, "desc")]);
}

#[test]
fn it_can_get_searchable_columns_and_keywords() {
    let request = request(json!({
        "columns": [
            { "data": "name", "searchable": "true", "search": { "value": "foo" } },
            { "data": "email", "searchable": "false", "search": { "value": "bar" } },
            { "data": "id", "searchable": "true", "search": { "value": "" } },
        ],
        "search": { "value": "keyword" },
    }));

    assert!(request.is_searchable());
    assert_eq!(request.keyword(), "keyword");
    assert_eq!(request.searchable_column_index(), [0, 2]);
    assert!(request.is_column_searchable(0, true));
    assert!(!request.is_column_searchable(1, true));
    assert!(!request.is_column_searchable(2, true));
    assert_eq!(request.column_keyword(0), "foo");
}

#[test]
fn it_reads_the_column_name_from_name_then_data() {
    let request = request(json!({ "columns": [{ "data": "a", "name": "b" }, { "data": "c", "name": "" }] }));

    assert_eq!(request.column_name(0).as_deref(), Some("b"));
    assert_eq!(request.column_name(1).as_deref(), Some("c"));
    assert_eq!(request.column_name(2), None);
}

#[test]
fn it_reads_paging() {
    let request = request(json!({ "draw": "5", "start": "10", "length": "25" }));
    assert_eq!((request.draw(), request.start(), request.length()), (5, 10, 25));
    assert!(request.is_paginationable());

    let all = super_request(json!({ "start": 0, "length": -1 }));
    assert!(!all.is_paginationable());

    let defaults = super_request(json!({ "draw": "x" }));
    assert_eq!((defaults.draw(), defaults.start(), defaults.length()), (0, 0, 10));
    assert!(!defaults.is_paginationable());
}

fn super_request(value: Value) -> DataTablesRequest {
    request(value)
}

#[test]
fn it_escapes_like_laravel() {
    assert_eq!(
        escape("<a href=\"x\">O'Neil & co</a>"),
        "&lt;a href=&quot;x&quot;&gt;O&#039;Neil &amp; co&lt;/a&gt;"
    );
}
