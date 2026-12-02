//! A port of the PHP package's `tests/Integration/CollectionDataTableTest.php`.

mod common;

use common::{name_and_email, request};
use laravel_datatables::{CollectionDataTable, DataTables};
use serde_json::{Value, json};

fn rows() -> Vec<Value> {
    (1..=20)
        .map(|index| {
            json!({
                "id": index,
                "name": format!("Record-{index}"),
                "email": format!("Email-{index}@example.com"),
            })
        })
        .collect()
}

fn table(input: Value) -> CollectionDataTable<Value> {
    DataTables::of(rows(), request(input)).unwrap()
}

fn names(output: &Value) -> Vec<String> {
    output["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test]
async fn it_returns_all_records_when_no_parameters_is_passed() -> laravel::Result<()> {
    let output = table(json!({})).to_array().await?;

    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 20);
    assert_eq!(output["data"].as_array().unwrap().len(), 20);
    assert!(output.get("disableOrdering").is_none());
    Ok(())
}

#[laravel::test]
async fn it_works_with_structs() -> laravel::Result<()> {
    #[derive(serde::Serialize)]
    struct Item {
        id: i64,
        name: String,
    }
    let items = vec![
        Item {
            id: 1,
            name: "<b>one</b>".to_owned(),
        },
        Item {
            id: 2,
            name: "two".to_owned(),
        },
    ];

    let output = DataTables::collection(items, request(json!({})))?
        .add_column("double", |item: &Item| item.id * 2)
        .to_array()
        .await?;

    assert_eq!(
        output["data"][0],
        json!({ "id": 1, "name": "&lt;b&gt;one&lt;/b&gt;", "double": 2 })
    );
    Ok(())
}

#[laravel::test]
async fn it_can_perform_global_and_multiple_term_search() -> laravel::Result<()> {
    let output = table(json!({ "columns": name_and_email(), "search": { "value": "record-19" } }))
        .to_array()
        .await?;
    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 1);

    let output = table(json!({ "columns": name_and_email(), "search": { "value": "Record-1 Email-19" } }))
        .to_array()
        .await?;
    assert_eq!(names(&output), ["Record-19"]);
    Ok(())
}

#[laravel::test]
async fn it_can_search_a_column_with_text_or_a_regex() -> laravel::Result<()> {
    let output = table(json!({
        "columns": [{ "data": "name", "searchable": "true", "search": { "value": "Record-1", "regex": "false" } }],
    }))
    .to_array()
    .await?;
    assert_eq!(output["recordsFiltered"], 11);

    let output = table(json!({
        "columns": [{ "data": "name", "searchable": "true", "search": { "value": "^record-1[0-2]$", "regex": "true" } }],
    }))
    .to_array()
    .await?;
    assert_eq!(names(&output), ["Record-10", "Record-11", "Record-12"]);
    Ok(())
}

#[laravel::test]
async fn it_orders_naturally_and_by_number() -> laravel::Result<()> {
    let output = table(json!({
        "columns": [{ "data": "id" }, { "data": "name" }],
        "order": [{ "column": 1, "dir": "asc" }],
        "start": 0,
        "length": 3,
    }))
    .to_array()
    .await?;
    assert_eq!(names(&output), ["Record-1", "Record-2", "Record-3"]);

    let output = table(json!({
        "columns": [{ "data": "id" }, { "data": "name" }],
        "order": [{ "column": 0, "dir": "desc" }],
        "start": 0,
        "length": 2,
    }))
    .to_array()
    .await?;
    assert_eq!(names(&output), ["Record-20", "Record-19"]);
    Ok(())
}

#[laravel::test]
async fn it_pages_and_numbers_rows() -> laravel::Result<()> {
    let output = table(json!({
        "columns": [{ "data": "id" }],
        "order": [{ "column": 0, "dir": "desc" }],
        "start": 4,
        "length": 2,
    }))
    .add_index_column()
    .to_array()
    .await?;
    assert_eq!(names(&output), ["Record-16", "Record-15"]);
    assert_eq!(output["data"][0]["DT_RowIndex"], 5);
    assert_eq!(output["data"][1]["DT_RowIndex"], 6);

    let output = table(json!({ "start": 0, "length": -1 })).to_array().await?;
    assert_eq!(output["data"].as_array().unwrap().len(), 20);
    Ok(())
}

#[laravel::test]
async fn it_can_skip_total_records() -> laravel::Result<()> {
    let output = table(json!({ "columns": name_and_email(), "search": { "value": "Record-19" } }))
        .skip_total_records()
        .with("extra", 1)
        .to_array()
        .await?;
    assert_eq!(output["recordsTotal"], 1);
    assert_eq!(output["recordsFiltered"], 1);
    assert_eq!(output["extra"], 1);
    Ok(())
}

#[laravel::test]
async fn invalid_column_names_fail() -> laravel::Result<()> {
    let error = table(json!({ "columns": [{ "data": "name;" }], "search": { "value": "x" } }))
        .to_array()
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Invalid column name: \"name;\".");
    Ok(())
}
