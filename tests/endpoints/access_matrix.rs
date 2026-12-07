//! `access-matrix.yaml` covers every operation of the `OpenAPI`, and the API answers as it says
//! (same rule as the crates of Mairie360_API). Every operation is called without a session and as
//! a user of each role: an allowed caller never gets 401 / 403 / 404, any other caller gets 403,
//! and an authenticated operation answers 401 without a session.
//!
//! Generic on purpose: a new API keeps this file, lists its routes in `access-matrix.yaml`, and
//! makes [`request`] build a valid call for each of them (path ids, query, body). An operation
//! whose access depends on a relation to a resource (creator, member, ...) also lists it under
//! `ownership`, and the API extends [`every_role_gets_what_the_matrix_says`] to call it as each
//! relation, like `crates/calendar/tests/endpoints/access_matrix.rs` of Mairie360_API.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering};

use actix_web::{test as actix_test, web, App};
use api_template::endpoints::swagger::{ApiDoc, BEARER_AUTH}; // change api name
use api_template::endpoints::{config, health}; // change api name
use mairie360_api_lib::database::db_interface::{ApiRequestDto, Database, QueryParam};
use mairie360_api_lib::security::JwtMiddleware;
use mairie360_api_lib::state::AppState;
use mairie360_api_lib::test_setup::queries_setup::{get_shared_db, seed_password_hash, ADMIN_ID};
use serde::Deserialize;
use serde_json::Value;
use utoipa::OpenApi;

use crate::common::api_db_url;
use crate::session_tokens::core_token;

const MATRIX: &str = include_str!("../../access-matrix.yaml");
/// `api` of the matrix: the name of the API.
const API: &str = "template"; // change api name
const ROLES: [&str; 5] = ["Admin", "Maire", "Responsable", "User", "Guest"];
/// Relations an API may list under `ownership`; it extends the calls when it uses them.
const RELATIONS: [&str; 3] = ["creator", "member", "responsable"];
/// Nothing listens on port 1: the session tokens of these calls carry no session id, so the gate
/// never reads Redis.
const UNREACHABLE_REDIS: &str = "redis://127.0.0.1:1";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Matrix {
    version: u32,
    api: String,
    roles: Vec<String>,
    operations: BTreeMap<String, Operation>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    access: String,
    #[serde(default)]
    roles: Vec<String>,
    #[serde(default)]
    ownership: Vec<String>,
    #[serde(default)]
    personal: Vec<String>,
    #[allow(dead_code)]
    note: Option<String>,
}

fn matrix() -> Matrix {
    yaml_serde::from_str(MATRIX).expect("access-matrix.yaml is valid")
}

/// The spec the API serves (`ApiDoc`, the contract the BFF is generated from), as JSON.
fn spec() -> Value {
    serde_json::to_value(ApiDoc::openapi()).expect("serializable OpenAPI contract")
}

/// "METHOD /path" of every operation of the spec, with whether it requires the JWT (an operation
/// without its own `security` inherits the top-level requirement).
fn spec_operations(spec: &Value) -> BTreeMap<String, bool> {
    let top_level_jwt = requires_jwt(&spec["security"]);
    let mut operations = BTreeMap::new();
    for (path, item) in spec["paths"].as_object().expect("paths") {
        for method in ["get", "post", "put", "patch", "delete"] {
            if let Some(operation) = item.get(method) {
                let secured = match operation.get("security") {
                    Some(security) => requires_jwt(security),
                    None => top_level_jwt,
                };
                operations.insert(format!("{} {path}", method.to_uppercase()), secured);
            }
        }
    }
    operations
}

fn requires_jwt(security: &Value) -> bool {
    security
        .as_array()
        .is_some_and(|reqs| reqs.iter().any(|req| req.get(BEARER_AUTH).is_some()))
}

#[test]
fn the_matrix_covers_every_operation_of_the_spec() {
    let matrix = matrix();
    assert_eq!((matrix.version, matrix.api.as_str()), (1, API));
    assert_eq!(matrix.roles, ROLES);
    let spec = spec_operations(&spec());
    let in_spec: BTreeSet<&String> = spec.keys().collect();
    let listed: BTreeSet<&String> = matrix.operations.keys().collect();
    let missing: Vec<_> = in_spec.difference(&listed).collect();
    let unknown: Vec<_> = listed.difference(&in_spec).collect();
    assert!(
        missing.is_empty(),
        "operations of the OpenAPI missing from access-matrix.yaml: {missing:?}"
    );
    assert!(
        unknown.is_empty(),
        "operations of access-matrix.yaml that the OpenAPI does not have: {unknown:?}"
    );
    for (name, op) in &matrix.operations {
        assert!(
            ["public", "authenticated"].contains(&op.access.as_str()),
            "{name}: access"
        );
        assert_eq!(
            spec[name],
            op.access == "authenticated",
            "{name}: the matrix says {} but the spec's `security` disagrees",
            op.access
        );
        assert!(
            op.roles.iter().all(|r| ROLES.contains(&r.as_str())),
            "{name}: unknown role"
        );
        assert!(
            op.ownership.iter().all(|o| RELATIONS.contains(&o.as_str())),
            "{name}: ownership"
        );
        if op.access == "authenticated" {
            assert!(
                !op.roles.is_empty() || !op.ownership.is_empty(),
                "{name}: nobody may call it"
            );
        }
        assert!(
            op.personal.iter().all(|f| !f.is_empty()),
            "{name}: personal"
        );
    }
}

#[test]
fn the_matrix_reader_refuses_an_unknown_key() {
    let typo = "version: 1\napi: x\nroles: []\noperations:\n  GET /health: {acces: public}\n";
    assert!(yaml_serde::from_str::<Matrix>(typo).is_err());
}

/// A fixture query run as the superuser (creating the callers), never by the code under test.
#[derive(Deserialize)]
struct FixtureSql {
    #[serde(skip)]
    sql: &'static str,
    #[serde(skip)]
    params: Vec<QueryParam>,
}

impl ApiRequestDto for FixtureSql {
    fn query_sql(&self) -> &'static str {
        self.sql
    }

    fn query_params(&self) -> &[QueryParam] {
        &self.params
    }
}

/// An account of `role` with no relation to any resource (the schema gives every account the
/// Guest role as well).
async fn user_with_role(db: &Database, role: &str) -> i32 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let email = format!(
        "access-matrix-{}-{}@template-api.test", // change api name
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let id: i32 = db
        .fetch_scalar(&FixtureSql {
            sql: "INSERT INTO users (first_name, last_name, email, password) \
                  VALUES ('Matrix', $1, $2, $3) RETURNING id",
            params: vec![
                QueryParam::Text(role.to_owned()),
                QueryParam::Text(email),
                QueryParam::Text(seed_password_hash().to_owned()),
            ],
        })
        .await
        .expect("caller created");
    if role != "Guest" {
        db.execute(&FixtureSql {
            sql: "INSERT INTO user_roles (user_id, role_id) SELECT $1, id FROM roles WHERE name = $2",
            params: vec![QueryParam::I32(id), QueryParam::Text(role.to_owned())],
        })
        .await
        .expect("role given");
    }
    id
}

/// The request of one operation. The template's operations take no parameter; a new API fills
/// the path ids, the query and the example body of the spec here.
fn request(name: &str) -> actix_test::TestRequest {
    let (method, path) = name.split_once(' ').expect("METHOD /path");
    let method = actix_web::http::Method::from_bytes(method.as_bytes()).expect("HTTP method");
    actix_test::TestRequest::default().method(method).uri(path)
}

#[actix_web::test]
async fn every_role_gets_what_the_matrix_says() {
    crate::session_tokens::set_jwt_env();
    // Mounted like `main.rs` (without the rate limiter, which is tested on its own).
    let state = AppState::new(UNREACHABLE_REDIS.to_owned(), api_db_url().await).await;
    let app = actix_test::init_service(
        App::new()
            .app_data(web::Data::new(state))
            .service(health::health)
            .service(health::ready)
            .service(web::scope("/api").wrap(JwtMiddleware).configure(config)),
    )
    .await;
    let status =
        |response: Result<actix_web::dev::ServiceResponse, actix_web::Error>| match response {
            Ok(response) => response.status().as_u16(),
            Err(error) => error.error_response().status().as_u16(),
        };

    let matrix = matrix();
    // Callers of each role, created only when an operation needs a session.
    let mut callers: Vec<(String, i32)> = Vec::new();
    if matrix.operations.values().any(|op| op.access != "public") {
        let (_container, superuser_url) = get_shared_db().await;
        let fixtures = Database::new(superuser_url).await;
        callers.push(("Admin".to_owned(), *ADMIN_ID.get().expect("seeded admin")));
        for role in &ROLES[1..] {
            callers.push(((*role).to_owned(), user_with_role(&fixtures, role).await));
        }
    }

    let mut failures = Vec::new();
    for (name, op) in &matrix.operations {
        let anonymous =
            status(actix_test::try_call_service(&app, request(name).to_request()).await);
        if op.access == "public" {
            if [401, 403, 404].contains(&anonymous) {
                failures.push(format!(
                    "{name}: public but got {anonymous} without a session"
                ));
            }
            continue;
        }
        if anonymous != 401 {
            failures.push(format!(
                "{name}: got {anonymous} without a session, expected 401"
            ));
        }
        for (role, user) in &callers {
            let allowed = op.roles.contains(role);
            let got = status(
                actix_test::try_call_service(
                    &app,
                    request(name)
                        .insert_header(("Authorization", format!("Bearer {}", core_token(*user))))
                        .to_request(),
                )
                .await,
            );
            if allowed && [401, 403, 404].contains(&got) {
                failures.push(format!(
                    "{name}: {role} is allowed by the matrix but got {got}"
                ));
            }
            if !allowed && got != 403 {
                failures.push(format!(
                    "{name}: {role} is not allowed by the matrix but got {got}, expected 403"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "the API does not answer as access-matrix.yaml says:\n{}",
        failures.join("\n")
    );
}
