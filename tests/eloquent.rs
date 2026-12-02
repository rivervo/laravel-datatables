//! A port of the PHP package's `tests/Integration/EloquentDataTableTest.php` and the parts of
//! `QueryDataTableTest.php` that apply to model queries.

mod common;

use common::{User, name_and_email, request, seed};
use laravel::db::{Direction, col};
use laravel::testing::prelude::*;
use laravel_datatables::{ColumnList, DataTables};
use serde_json::{Value, json};

async fn users(input: Value) -> laravel_datatables::QueryDataTable<User, User> {
    DataTables::eloquent(User::query(), request(input)).unwrap()
}

fn names(output: &Value) -> Vec<String> {
    output["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

#[laravel::test(app = common::create)]
async fn it_returns_all_records_when_no_parameters_is_passed(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({})).await.to_array().await?;

    assert_eq!(output["draw"], 0);
    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 20);
    assert_eq!(output["data"].as_array().unwrap().len(), 20);
    assert_eq!(output["disableOrdering"], false);
    assert!(output.get("input").is_none());
    assert!(output["data"][0].get("password").is_none());
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_answers_a_datatables_request_over_http(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get(
        "/api/users?draw=3&start=0&length=5&search[value]=Record-1&search[regex]=false\
         &columns[0][data]=name&columns[0][name]=&columns[0][searchable]=true&columns[0][orderable]=true\
         &columns[0][search][value]=&columns[0][search][regex]=false\
         &columns[1][data]=email&columns[1][searchable]=true&columns[1][orderable]=true\
         &order[0][column]=0&order[0][dir]=desc",
    )
    .await
    .assert_ok()
    .assert_header("content-type", "application/json")
    .assert_json(json!({
        "draw": 3,
        "recordsTotal": 20,
        "recordsFiltered": 11,
        "data": [{ "name": "Record-19" }, { "name": "Record-18" }],
    }))
    .assert_json_count_at("data", 5);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_perform_global_search(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "Record-19" } }))
        .await
        .to_array()
        .await?;

    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 1);
    assert_eq!(names(&output), ["Record-19"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_global_search_ignores_case(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "rEcOrD-19" } }))
        .await
        .to_array()
        .await?;

    assert_eq!(output["recordsFiltered"], 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_perform_multiple_term_global_search(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "Record-19 Email-19" } }))
        .await
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 1);

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "Record-19 Email-18" } }))
        .await
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 0);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_search_with_starts_with(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let columns = json!([{ "data": "name", "searchable": "true" }]);

    let output = users(json!({ "columns": columns, "search": { "value": "Record-2" } }))
        .await
        .starts_with_search(true)
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 2);

    let output = users(json!({ "columns": columns, "search": { "value": "ecord-2" } }))
        .await
        .starts_with_search(true)
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 0);
    Ok(())
}

#[laravel::test(app = common::create_wildcards)]
async fn it_can_search_with_wildcards(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let columns = json!([{ "data": "name", "searchable": "true" }]);

    let output = users(json!({ "columns": columns, "search": { "value": "Rd20" } }))
        .await
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 1);

    let output = users(json!({ "columns": columns, "search": { "value": "Rd20" } }))
        .await
        .smart(false)
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 1);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_search_a_column(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [
            { "data": "name", "searchable": "true", "search": { "value": "Record-1", "regex": "false" } },
            { "data": "color", "searchable": "true", "search": { "value": "red" } },
        ],
    }))
    .await
    .to_array()
    .await?;

    // Record-10, 12, 14, 16, 18.
    assert_eq!(output["recordsFiltered"], 5);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_skips_columns_that_are_not_searchable_or_orderable(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [
            { "data": "name", "searchable": "false", "orderable": "false", "search": { "value": "Record-1" } },
        ],
        "search": { "value": "Record-19" },
        "order": [{ "column": 0, "dir": "desc" }],
    }))
    .await
    .to_array()
    .await?;

    assert_eq!(output["recordsFiltered"], 20);
    assert_eq!(output["data"][0]["name"], "Record-1");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_order_and_page(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [{ "data": "id" }, { "data": "name" }],
        "order": [{ "column": 0, "dir": "desc" }],
        "start": 5,
        "length": 3,
    }))
    .await
    .to_array()
    .await?;

    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(names(&output), ["Record-15", "Record-14", "Record-13"]);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_length_of_minus_one_returns_every_record(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "start": 0, "length": -1 })).await.to_array().await?;
    assert_eq!(output["data"].as_array().unwrap().len(), 20);

    let output = users(json!({ "start": 0, "length": 10 })).await.to_array().await?;
    assert_eq!(output["data"].as_array().unwrap().len(), 10);
    Ok(())
}

#[laravel::test(app = common::create_max_length)]
async fn the_max_length_caps_the_page(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "start": 0, "length": -1 })).await.to_array().await?;
    assert_eq!(output["data"].as_array().unwrap().len(), 5);

    let output = users(json!({ "start": 0, "length": -1 }))
        .await
        .ignore_max_length()
        .to_array()
        .await?;
    assert_eq!(output["data"].as_array().unwrap().len(), 20);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_set_total_and_filtered_records(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({})).await.set_total_records(10).to_array().await?;
    assert_eq!(
        (output["recordsTotal"].clone(), output["recordsFiltered"].clone()),
        (json!(10), json!(10))
    );

    let output = users(json!({})).await.set_total_records(0).to_array().await?;
    assert_eq!(
        (output["recordsTotal"].clone(), output["recordsFiltered"].clone()),
        (json!(0), json!(0))
    );

    let output = users(json!({})).await.set_filtered_records(10).to_array().await?;
    assert_eq!(
        (output["recordsTotal"].clone(), output["recordsFiltered"].clone()),
        (json!(20), json!(10))
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_skip_total_records_count_query(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({})).await.skip_total_records().to_array().await?;
    assert_eq!(
        (output["recordsTotal"].clone(), output["recordsFiltered"].clone()),
        (json!(20), json!(20))
    );

    let output = users(json!({ "columns": name_and_email(), "search": { "value": "Record-19" } }))
        .await
        .skip_total_records()
        .to_array()
        .await?;
    assert_eq!(
        (output["recordsTotal"].clone(), output["recordsFiltered"].clone()),
        (json!(1), json!(1))
    );
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_does_not_allow_search_on_added_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [
            { "data": "foo", "name": "foo", "searchable": "true", "orderable": "true" },
            { "data": "name", "name": "name", "searchable": "true", "orderable": "true" },
            { "data": "email", "name": "email", "searchable": "true", "orderable": "true" },
        ],
        "search": { "value": "Record-19" },
    }))
    .await
    .add_column("foo", |_: &User| "bar")
    .to_array()
    .await?;

    assert_eq!(output["recordsFiltered"], 1);
    assert_eq!(output["data"][0]["foo"], "bar");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_adds_columns_at_a_position_and_edits_and_removes_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "length": 1, "start": 0 }))
        .await
        .add_column_at("first", |user: &User| user.id * 10, Some(0))
        .edit_column("email", |user: &User| format!("<{}>", user.name))
        .remove_column(["created_at", "updated_at", "color"])
        .to_array()
        .await?;

    let row = output["data"][0].as_object().unwrap();
    assert_eq!(row.keys().collect::<Vec<_>>(), ["first", "id", "name", "email"]);
    assert_eq!(row["first"], 10);
    assert_eq!(row["email"], "&lt;Record-1&gt;");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_returns_only_the_selected_columns(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({})).await.only(["name"]).to_array().await?;

    assert!(output["data"][0].get("id").is_none());
    assert_eq!(output["data"][0]["name"], "Record-1");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_escapes_html_unless_the_column_is_raw(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let link = "<a href=\"#\">Allowed</a>";

    let output = users(json!({}))
        .await
        .add_column("foo", move |_: &User| link)
        .add_column("action", move |_: &User| link)
        .edit_column("name", move |_: &User| link)
        .to_array()
        .await?;
    assert_eq!(
        output["data"][0]["foo"],
        "&lt;a href=&quot;#&quot;&gt;Allowed&lt;/a&gt;"
    );
    assert_eq!(
        output["data"][0]["name"],
        "&lt;a href=&quot;#&quot;&gt;Allowed&lt;/a&gt;"
    );
    // `action` is a raw column in the default configuration.
    assert_eq!(output["data"][0]["action"], link);

    let output = users(json!({}))
        .await
        .add_column("foo", move |_: &User| link)
        .edit_column("name", move |_: &User| link)
        .raw_columns(["name"])
        .to_array()
        .await?;
    assert_ne!(output["data"][0]["foo"], link);
    assert_eq!(output["data"][0]["name"], link);

    let output = users(json!({}))
        .await
        .edit_column("name", move |_: &User| link)
        .edit_column("email", move |_: &User| link)
        .escape_columns(ColumnList::Only(vec!["name".to_owned()]))
        .to_array()
        .await?;
    assert_ne!(output["data"][0]["name"], link);
    assert_eq!(output["data"][0]["email"], link);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_return_and_edit_the_auto_index_column(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let columns = json!([
        { "data": "DT_RowIndex", "name": "index", "searchable": "false", "orderable": "false" },
        { "data": "name", "name": "name", "searchable": "true", "orderable": "true" },
        { "data": "email", "name": "email", "searchable": "true", "orderable": "true" },
    ]);

    let output = users(json!({ "columns": columns, "search": { "value": "Record-19" } }))
        .await
        .add_index_column()
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 1);
    assert_eq!(output["data"][0]["DT_RowIndex"], 1);

    let output = users(json!({ "columns": columns, "search": { "value": "Record-19" } }))
        .await
        .add_index_column()
        .edit_column("DT_RowIndex", |user: &User| {
            format!("<a href=\"/users/{}\">1</a>", user.id)
        })
        .raw_columns(["DT_RowIndex"])
        .to_array()
        .await?;
    assert_eq!(output["data"][0]["DT_RowIndex"], "<a href=\"/users/19\">1</a>");

    let output = users(json!({ "start": 10, "length": 2 }))
        .await
        .add_index_column()
        .to_array()
        .await?;
    assert_eq!(output["data"][0]["DT_RowIndex"], 11);
    assert_eq!(output["data"][1]["DT_RowIndex"], 12);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_allows_search_on_added_columns_with_a_custom_filter(_app: Application) -> laravel::Result<()> {
    seed().await?;
    let columns = json!([
        { "data": "foo", "name": "foo", "searchable": "true", "orderable": "true" },
        { "data": "name", "name": "name", "searchable": "true", "orderable": "true" },
    ]);

    // The global search ORs the custom condition with the other columns.
    let output = users(json!({ "columns": columns, "search": { "value": "Record-19" } }))
        .await
        .add_column("foo", |_: &User| "bar")
        .filter_column("foo", |_keyword| col("color").eq("red"))
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 11);

    // The column search ANDs it.
    let output = users(json!({
        "columns": [
            { "data": "foo", "searchable": "true", "search": { "value": "red" } },
            { "data": "name", "searchable": "true", "search": { "value": "Record-1" } },
        ],
    }))
    .await
    .add_column("foo", |_: &User| "bar")
    .filter_column("foo", |keyword| col("color").eq(keyword.to_owned()))
    .to_array()
    .await?;
    assert_eq!(output["recordsFiltered"], 5);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_can_order_with_a_custom_order_and_filter(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({
        "columns": [{ "data": "name" }],
        "order": [{ "column": 0, "dir": "asc" }],
        "length": 2,
        "start": 0,
    }))
    .await
    .order_column("name", |query, direction| {
        query.order_by(col("id").order(if direction == Direction::Asc {
            Direction::Desc
        } else {
            Direction::Asc
        }))
    })
    .to_array()
    .await?;
    assert_eq!(names(&output), ["Record-20", "Record-19"]);

    let output = users(json!({ "search": { "value": "Record-1" }, "columns": [{ "data": "name" }] }))
        .await
        .filter(|query| query.filter(col("color").eq("blue")), false)
        .order(|query| query.order_by(col("id").desc()))
        .to_array()
        .await?;
    assert_eq!(output["recordsFiltered"], 10);
    assert_eq!(output["data"][0]["name"], "Record-19");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn it_sets_row_variables_and_extra_payload(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "length": 1, "start": 0 }))
        .await
        .set_row_id("id")
        .set_row_class_using(|user: &User| if user.id % 2 == 0 { "even" } else { "odd" })
        .set_row_data([("source", "users")])
        .add_row_data("user-id", |user: &User| user.id)
        .add_row_attr("title", |user: &User| user.name.clone())
        .with("extra", json!({ "count": 3 }))
        .to_array()
        .await?;

    let row = &output["data"][0];
    assert_eq!(row["DT_RowId"], 1);
    assert_eq!(row["DT_RowClass"], "odd");
    assert_eq!(row["DT_RowData"], json!({ "source": "users", "user-id": 1 }));
    assert_eq!(row["DT_RowAttr"], json!({ "title": "Record-1" }));
    assert_eq!(output["extra"], json!({ "count": 3 }));

    let output = users(json!({ "length": 1, "start": 0 }))
        .await
        .set_row_id("row-{{ $id }}")
        .to_array()
        .await;
    assert!(output.is_err(), "Blade templates aren't rendered");
    Ok(())
}

#[laravel::test(app = common::create)]
async fn make_false_returns_rows_as_lists(app: Application) -> laravel::Result<()> {
    seed().await?;

    app.get("/api/users/flat?start=0&length=1")
        .await
        .assert_ok()
        .assert_json(json!({ "data": [[1, "Record-1"]] }));
    Ok(())
}

#[laravel::test(app = common::create)]
async fn min_search_length_rejects_short_keywords(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let error = users(json!({ "columns": name_and_email(), "search": { "value": "Re" } }))
        .await
        .min_search_length(3)
        .to_array()
        .await
        .unwrap_err();
    assert_eq!(error.to_string(), "Please enter at least 3 characters to search.");
    Ok(())
}

#[laravel::test(app = common::create_debug)]
async fn in_debug_mode_errors_are_returned_with_the_input(_app: Application) -> laravel::Result<()> {
    seed().await?;

    let output = users(json!({ "draw": 2, "columns": [{ "data": "name;drop" }], "search": { "value": "x" } }))
        .await
        .to_array()
        .await?;

    assert_eq!(output["draw"], 2);
    assert_eq!(output["recordsTotal"], 20);
    assert_eq!(output["recordsFiltered"], 0);
    assert_eq!(output["data"], json!([]));
    assert_eq!(
        output["error"],
        "Exception Message:\n\nInvalid column name: \"name;drop\"."
    );

    let output = users(json!({ "draw": 2 })).await.to_array().await?;
    assert_eq!(output["input"], json!({ "draw": 2 }));
    Ok(())
}

#[laravel::test(app = common::create_error_message)]
async fn a_configured_error_message_is_shown_instead(_app: Application) -> laravel::Result<()> {
    let output = users(json!({ "columns": [{ "data": "name;drop" }], "search": { "value": "x" } }))
        .await
        .to_array()
        .await?;

    assert_eq!(output["error"], "Something went wrong.");
    Ok(())
}
