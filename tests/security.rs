//! Only allowed column names reach SQL: requested names are checked, must be allowed, and are
//! quoted as identifiers; keywords are bound.

mod common;

use common::{User, request, seed};
use laravel::testing::prelude::*;
use laravel_datatables::{DataTables, DataTablesError};
use serde_json::json;

const INJECTIONS: [&str; 6] = [
    "name); DROP TABLE users; --",
    "name` = 1 or 1=1 --",
    "name\" OR \"1\"=\"1",
    "(select password from users limit 1)",
    "name/**/or/**/1=1",
    "id' --",
];

#[laravel::test(app = common::create)]
async fn requested_column_names_with_sql_are_rejected(_app: Application) -> laravel::Result<()> {
    seed().await?;

    for column in INJECTIONS {
        for input in [
            json!({ "columns": [{ "data": column }], "search": { "value": "x" } }),
            json!({ "columns": [{ "data": "name", "name": column, "search": { "value": "x" } }] }),
            json!({ "columns": [{ "data": column }], "order": [{ "column": 0, "dir": "asc" }] }),
        ] {
            let error = DataTables::eloquent(User::query(), request(input))?
                .to_array()
                .await
                .unwrap_err();
            assert_eq!(
                error.to_string(),
                DataTablesError::InvalidColumnName(column.to_owned()).to_string()
            );
        }
    }

    assert_eq!(laravel::db::table("users").count().await?, 20);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn valid_looking_names_that_are_not_allowed_never_reach_sql(_app: Application) -> laravel::Result<()> {
    seed().await?;

    // Each of these would fail as SQL (unknown column or table); none is allowed, so the
    // request is answered without searching or sorting by them.
    for column in [
        "missing",
        "users.missing",
        "other.name",
        "name->secret",
        "sqlite_master.sql",
    ] {
        let output = DataTables::eloquent(
            User::query(),
            request(json!({
                "columns": [{ "data": column, "search": { "value": "Record-1" } }],
                "search": { "value": "Record-19" },
                "order": [{ "column": 0, "dir": "desc" }],
            })),
        )?
        .to_array()
        .await?;
        assert_eq!(output["recordsFiltered"], 20, "{column}");
    }

    // The table's own columns, with or without the table, are allowed. As in PHP, a name with
    // ` as ` stands for the column before it, so only `name` reaches SQL here.
    for column in ["name", "users.name", "name as id from users --"] {
        let output = DataTables::eloquent(
            User::query(),
            request(json!({ "columns": [{ "data": column }], "search": { "value": "Record-19" } })),
        )?
        .to_array()
        .await?;
        assert_eq!(output["recordsFiltered"], 1, "{column}");
    }
    Ok(())
}

#[laravel::test(app = common::create)]
async fn blacklisted_columns_are_neither_searched_nor_sorted(_app: Application) -> laravel::Result<()> {
    seed().await?;

    // `password` is a model column but blacklisted by default.
    let output = DataTables::eloquent(
        User::query(),
        request(json!({
            "columns": [{ "data": "password", "search": { "value": "secret-19" } }],
            "search": { "value": "secret-19" },
        })),
    )?
    .to_array()
    .await?;
    assert_eq!(output["recordsFiltered"], 20);

    // A whitelist allows only its columns: `email` isn't searched, so nothing matches.
    let input = json!({ "columns": [{ "data": "name" }, { "data": "email" }], "search": { "value": "Email-19" } });
    let output = DataTables::eloquent(User::query(), request(input.clone()))?
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 1);
    let output = DataTables::eloquent(User::query(), request(input))?
        .whitelist(laravel_datatables::ColumnList::Only(vec!["name".to_owned()]))
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn keywords_are_bound_not_spliced(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = DataTables::eloquent(
        User::query(),
        request(json!({
            "columns": [{ "data": "name" }],
            "search": { "value": "' OR '1'='1" },
        })),
    )?
    .set_multi_term(false)
    .to_array()
    .await?;
    assert_eq!(output["recordsFiltered"], 0);
    Ok(())
}
