#![allow(dead_code)]

use laravel::db::{self, values};
use laravel::foundation::ApplicationBuilder;
use laravel::http::{Request, Response};
use laravel::model::model;
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel_datatables::{DataTables, DataTablesRequest, DataTablesServiceProvider};
use serde::Serialize;
use serde_json::{Map, Value, json};

#[model]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: Option<String>,
    pub color: Option<String>,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

/// A row of a table query.
#[derive(db::FromRow, Serialize)]
pub struct UserRecord {
    pub id: i64,
    pub name: String,
    pub email: String,
}

/// GET /users, the PHP tests' `/eloquent/users` endpoint.
async fn users(request: Request) -> laravel::Result<Response> {
    DataTables::of(User::query(), &request)?.to_json().await
}

/// GET /users/flat: `make(false)`, rows as lists.
async fn users_flat(request: Request) -> laravel::Result<Response> {
    DataTables::of(User::query(), &request)?
        .only(["id", "name"])
        .make(false)
        .await
}

laravel::db::migrations!(fn migrations = "tests/database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("DATABASE_URL", "sqlite::memory:"), ("APP_DEBUG", "false")])
        .with_providers(|providers| {
            providers.add(DataTablesServiceProvider);
        })
        .with_routing(|routing, _| {
            routing.api(|route| {
                route.get("/users", users);
                route.get("/users/flat", users_flat);
            });
        })
        .with_migrations(migrations())
        .refresh_database()
}

pub fn create() -> Application {
    configure().create()
}

/// Debug mode on, so errors become the response's `error` message.
pub fn create_debug() -> Application {
    configure().with_envs([("APP_DEBUG", "true")]).create()
}

/// Search with `use_wildcards`.
pub fn create_wildcards() -> Application {
    configure()
        .with_config(|config, _| {
            config
                .section_mut::<laravel_datatables::DataTablesConfig>()
                .search
                .use_wildcards = true;
        })
        .create()
}

/// Pages of at most five records.
pub fn create_max_length() -> Application {
    configure()
        .with_config(|config, _| {
            config.section_mut::<laravel_datatables::DataTablesConfig>().max_length = Some(5);
        })
        .create()
}

/// `DATATABLES_ERROR` set to a message.
pub fn create_error_message() -> Application {
    configure()
        .with_envs([("DATATABLES_ERROR", "Something went wrong.")])
        .create()
}

/// Twenty users, `Record-1` to `Record-20`, with `Email-N@example.com`, like the PHP tests.
pub async fn seed() -> laravel::Result<()> {
    for index in 1..=20_i64 {
        db::table("users")
            .insert(values! {
                name: format!("Record-{index}"),
                email: format!("Email-{index}@example.com"),
                password: format!("secret-{index}"),
                color: if index % 2 == 0 { "red" } else { "blue" },
            })
            .await?;
    }
    Ok(())
}

/// The DataTables input, from JSON.
pub fn request(value: Value) -> DataTablesRequest {
    match value {
        Value::Object(map) => DataTablesRequest::new(map),
        _ => panic!("the input must be an object"),
    }
}

/// The usual `name` and `email` columns, searchable and orderable.
pub fn name_and_email() -> Value {
    json!([
        { "data": "name", "name": "name", "searchable": "true", "orderable": "true" },
        { "data": "email", "name": "email", "searchable": "true", "orderable": "true" },
    ])
}

pub fn input(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => panic!("the input must be an object"),
    }
}
