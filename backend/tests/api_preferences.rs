mod common;

use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{
        Method, Request, StatusCode,
        header::{AUTHORIZATION, CONTENT_TYPE},
    },
};
use chrono::{DateTime, NaiveDate, Utc};
use common::*;
use http_body_util::BodyExt;
use raid_scheduler_backend::{
    domain::{MEMBER_COLORS, UserId},
    services::clock::FixedClock,
};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    auth: Option<String>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(auth) = auth {
        builder = builder.header(AUTHORIZATION, auth);
    }

    let body = if let Some(body) = body {
        builder = builder.header(CONTENT_TYPE, "application/json");
        Body::from(body.to_string())
    } else {
        Body::empty()
    };

    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, value)
}

async fn internal_user_id(pool: &sqlx::SqlitePool, telegram_id: i64) -> UserId {
    let raw: i64 = sqlx::query_scalar("SELECT id FROM users WHERE telegram_id = ?")
        .bind(telegram_id)
        .fetch_one(pool)
        .await
        .unwrap();
    UserId::new(raw).unwrap()
}

async fn set_timezone(app: &Router, init_data: &str, timezone: &str) {
    let (status, body) = call(
        app,
        Method::PUT,
        "/api/me/timezone",
        Some(auth_header(init_data)),
        Some(json!({ "timezone": timezone })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "timezone setup failed: {body}");
}

#[tokio::test]
async fn groups_and_preferences_round_trip_per_planned_week() {
    let (app, db) = test_api().await;
    let telegram_id = 41_001;
    let init_data = sign_init_data(TEST_BOT_TOKEN, telegram_id, now_secs(), "Владелец");

    let (status, _) = call(
        &app,
        Method::POST,
        "/api/auth/telegram",
        None,
        Some(json!({ "initData": init_data })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let owner = internal_user_id(&db.pool, telegram_id).await;
    let group = seed_group_with_weeks(&db.pool, owner, "Календарь", 2).await;
    set_timezone(&app, &init_data, "Asia/Tbilisi").await;
    let path = format!("/api/groups/{}/preferences", group.id.get());

    let (status, body) = call(
        &app,
        Method::GET,
        "/api/groups",
        Some(auth_header(&init_data)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["groups"].as_array().unwrap().len(), 1);
    assert_eq!(body["groups"][0]["id"], group.id.get().to_string());
    assert_eq!(body["groups"][0]["role"], "owner");
    assert_eq!(body["groups"][0]["color"], MEMBER_COLORS[0]);
    assert_eq!(body["groups"][0]["planning_weeks"], 2);
    assert_eq!(body["groups"][0]["setup_completed"], false);

    let (status, body) = call(
        &app,
        Method::GET,
        &path,
        Some(auth_header(&init_data)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["timezone"], "Asia/Tbilisi");
    assert_eq!(body["planning_weeks"], 2);
    let weeks = body["weeks"].as_array().unwrap();
    assert_eq!(weeks.len(), 2);
    assert_eq!(weeks[0]["week_index"], 0);
    assert_eq!(weeks[0]["setup_completed"], false);
    assert_eq!(weeks[1]["week_index"], 1);
    assert_eq!(weeks[1]["setup_completed"], false);

    let (status, body) = call(
        &app,
        Method::PUT,
        &path,
        Some(auth_header(&init_data)),
        Some(json!({
            "weeks": [{
                "week_index": 0,
                "intervals": [
                    { "weekday": 3, "start_minute": 660, "end_minute": 720 },
                    { "weekday": 1, "start_minute": 600, "end_minute": 660 }
                ]
            }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["weeks"][0]["setup_completed"], true);
    assert_eq!(body["weeks"][0]["intervals"][0]["weekday"], 1);
    assert_eq!(body["weeks"][0]["intervals"][1]["weekday"], 3);
    assert_eq!(
        body["weeks"][1]["setup_completed"], false,
        "week two remains pending"
    );

    let (status, body) = call(
        &app,
        Method::PUT,
        &path,
        Some(auth_header(&init_data)),
        Some(json!({ "weeks": [{ "week_index": 1, "intervals": [] }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body["weeks"][1]["setup_completed"], true,
        "empty save completes the week"
    );
    assert_eq!(body["weeks"][0]["intervals"].as_array().unwrap().len(), 2);

    let (_, body) = call(
        &app,
        Method::GET,
        "/api/groups",
        Some(auth_header(&init_data)),
        None,
    )
    .await;
    assert_eq!(
        body["groups"][0]["setup_completed"], true,
        "overall setup completes when every week is saved"
    );

    let (status, body) = call(
        &app,
        Method::PUT,
        &path,
        Some(auth_header(&init_data)),
        Some(json!({ "weeks": [{ "week_index": 0, "intervals": [] }] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["weeks"][0]["intervals"].as_array().unwrap().len(), 0);
    assert_eq!(
        body["weeks"][0]["setup_completed"], true,
        "empty save stays completed"
    );
    assert_eq!(
        count(&db.pool, "SELECT COUNT(*) FROM weekly_preferences").await,
        0
    );
}

async fn fixed_clock_app(now: &str) -> (Router, TestDb) {
    let test_db = test_db().await;
    let fixed_now = DateTime::parse_from_rfc3339(now)
        .unwrap()
        .with_timezone(&Utc);
    let app = test_router_with_clock(
        &test_db.pool,
        test_auth_settings(),
        Arc::new(FixedClock::new(fixed_now)),
    );
    (app, test_db)
}

async fn preferences_response_for_clock(now: &str, telegram_id: i64) -> Value {
    let (app, db) = fixed_clock_app(now).await;
    let init_data = sign_init_data(TEST_BOT_TOKEN, telegram_id, now_secs(), "Участник");
    let (status, _) = call(
        &app,
        Method::POST,
        "/api/auth/telegram",
        None,
        Some(json!({ "initData": init_data })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let owner = internal_user_id(&db.pool, telegram_id).await;
    let group = seed_group_at(
        &db.pool,
        owner,
        "Якорь периода",
        4,
        NaiveDate::from_ymd_opt(2026, 11, 16).unwrap(),
    )
    .await;
    set_timezone(&app, &init_data, "Europe/Berlin").await;

    let path = format!("/api/groups/{}/preferences", group.id.get());
    let (status, body) = call(
        &app,
        Method::GET,
        &path,
        Some(auth_header(&init_data)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

#[tokio::test]
async fn preferences_report_the_current_planned_week() {
    let body = preferences_response_for_clock("2026-12-09T10:00:00Z", 41_301).await;

    assert_eq!(body["plan_start_date"], "2026-11-16");
    assert_eq!(body["planning_weeks"], 4);
    assert_eq!(body["current_week_index"], 3);
    assert_eq!(body["plan_expired"], false);
    assert_eq!(body["weeks"][3]["start_date"], "2026-12-07");
}

#[tokio::test]
async fn preferences_report_an_expired_plan_and_clamp_the_week() {
    let body = preferences_response_for_clock("2026-12-15T10:00:00Z", 41_302).await;

    assert_eq!(body["plan_start_date"], "2026-11-16");
    assert_eq!(body["current_week_index"], 3);
    assert_eq!(body["plan_expired"], true);
}

#[tokio::test]
async fn preference_validation_returns_stable_errors_and_writes_nothing() {
    let (app, db) = test_api().await;
    let telegram_id = 41_101;
    let init_data = sign_init_data(TEST_BOT_TOKEN, telegram_id, now_secs(), "Валидатор");

    call(
        &app,
        Method::POST,
        "/api/auth/telegram",
        None,
        Some(json!({ "initData": init_data })),
    )
    .await;
    let owner = internal_user_id(&db.pool, telegram_id).await;
    let group = seed_group(&db.pool, owner, "Ошибки").await;
    set_timezone(&app, &init_data, "Europe/Berlin").await;
    let path = format!("/api/groups/{}/preferences", group.id.get());

    let invalid_bodies = [
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 1, "start_minute": 600, "end_minute": 660 },
            { "weekday": 1, "start_minute": 630, "end_minute": 690 }
        ]}]}),
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 0, "start_minute": 600, "end_minute": 660 }
        ]}]}),
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 8, "start_minute": 600, "end_minute": 660 }
        ]}]}),
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 1, "start_minute": 615, "end_minute": 660 }
        ]}]}),
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 1, "start_minute": 600, "end_minute": 600 }
        ]}]}),
        json!({ "weeks": [{ "week_index": 0, "intervals": [
            { "weekday": 1, "start_minute": 600, "end_minute": 1441 }
        ]}]}),
        // The group plans one week, so index 1 is outside the plan.
        json!({ "weeks": [{ "week_index": 1, "intervals": [] }] }),
        json!({ "weeks": [
            { "week_index": 0, "intervals": [] },
            { "week_index": 0, "intervals": [] }
        ]}),
    ];

    for body in invalid_bodies {
        let (status, response) = call(
            &app,
            Method::PUT,
            &path,
            Some(auth_header(&init_data)),
            Some(body),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{response}");
        assert_eq!(response["error"]["code"], "VALIDATION_ERROR");
    }

    assert_eq!(
        count(&db.pool, "SELECT COUNT(*) FROM weekly_preferences").await,
        0
    );
    let setup: Option<i64> = sqlx::query_scalar(
        "SELECT setup_completed_at FROM group_members WHERE group_id = ? AND user_id = ?",
    )
    .bind(group.id.get())
    .bind(owner.get())
    .fetch_one(&db.pool)
    .await
    .unwrap();
    assert!(setup.is_none());
}

#[tokio::test]
async fn preferences_require_membership_and_a_timezone() {
    let (app, db) = test_api().await;
    let owner_init = sign_init_data(TEST_BOT_TOKEN, 41_201, now_secs(), "Владелец");
    let outsider_init = sign_init_data(TEST_BOT_TOKEN, 41_202, now_secs(), "Чужой");
    let no_tz_init = sign_init_data(TEST_BOT_TOKEN, 41_203, now_secs(), "Без зоны");

    for init in [&owner_init, &outsider_init, &no_tz_init] {
        let (status, _) = call(
            &app,
            Method::POST,
            "/api/auth/telegram",
            None,
            Some(json!({ "initData": init })),
        )
        .await;
        assert_eq!(status, StatusCode::OK);
    }

    let owner = internal_user_id(&db.pool, 41_201).await;
    let group = seed_group(&db.pool, owner, "Закрытая").await;
    set_timezone(&app, &owner_init, "Asia/Tbilisi").await;
    set_timezone(&app, &outsider_init, "Europe/Berlin").await;

    let path = format!("/api/groups/{}/preferences", group.id.get());

    let (status, body) = call(
        &app,
        Method::GET,
        &path,
        Some(auth_header(&outsider_init)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "NOT_A_MEMBER");

    let (status, body) = call(
        &app,
        Method::PUT,
        &path,
        Some(auth_header(&outsider_init)),
        Some(json!({ "weeks": [{ "week_index": 0, "intervals": [] }] })),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body["error"]["code"], "NOT_A_MEMBER");

    let (status, body) = call(
        &app,
        Method::GET,
        &path,
        Some(auth_header(&no_tz_init)),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["error"]["code"], "TIMEZONE_REQUIRED");

    let decisions = [Method::GET, Method::PUT];
    for method in decisions {
        let body = if method == Method::PUT {
            Some(json!({ "weeks": [{ "week_index": 0, "intervals": [] }] }))
        } else {
            None
        };
        let (status, response) = call(
            &app,
            method,
            "/api/groups/999999/preferences",
            Some(auth_header(&owner_init)),
            body,
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        assert_eq!(response["error"]["code"], "NOT_A_MEMBER");
    }
}
