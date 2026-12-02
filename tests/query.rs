//! A port of the PHP package's `tests/Integration/QueryDataTableTest.php`: table queries.

mod common;

use common::{UserRecord, name_and_email, request, seed};
use laravel::db;
use laravel::testing::prelude::*;
use laravel_datatables::{DataTables, QueryDataTable};
use serde_json::{Value, json};

fn users(input: Value) -> QueryDataTable<(), UserRecord> {
    DataTables::query::<UserRecord>(db::table("users").select(["id", "name", "email"]), request(input)).unwrap()
}

#[laravel::test(app = common::create)]
async fn it_returns_all_records_when_no_parameters_is_passed(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({})).to_array().await?;

    assert_eq!(output["draw"], 0);
    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 20);
    assert_eq!(
        output["data"][0],
        json!({ "id": 1, "name": "Record-1", "email": "Email-1@example.com" })
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_perform_global_search_on_declared_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "Record-19" } }))
        .columns(["id", "name", "email"])
        .to_array()
        .await?;

    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 1);
    assert_eq!(output["data"][0]["name"], "Record-19");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn undeclared_columns_are_neither_searched_nor_sorted(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": name_and_email(),
        "search": { "value": "Record-19" },
        "order": [{ "column": 0, "dir": "desc" }],
    }))
    .to_array()
    .await?;

    assert_eq!(output["recordsFiltered"], 20);
    assert_eq!(output["data"][0]["name"], "Record-1");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_orders_and_pages_by_declared_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [{ "data": "id" }, { "data": "name" }],
        "order": [{ "column": 0, "dir": "desc" }],
        "start": 0,
        "length": 2,
    }))
    .columns(["id", "name"])
    .to_array()
    .await?;

    assert_eq!(output["data"][0]["id"], 20);
    assert_eq!(output["data"][1]["id"], 19);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn column_positions_map_to_declared_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    // `make(false)` tables send each column's position as its `data`.
    let output = users(json!({
        "columns": [{ "data": "0" }, { "data": "1" }],
        "order": [{ "column": 1, "dir": "desc" }],
        "start": 0,
        "length": 1,
    }))
    .columns(["id", "name"])
    .to_array()
    .await?;

    assert_eq!(output["data"][0]["name"], "Record-9");
    Ok(())
}
