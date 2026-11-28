#![allow(dead_code)]

use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use hmac::{Hmac, Mac};
use raid_scheduler_backend::{
    api::{self, AppState},
    auth::AuthSettings,
    config::{Config, SecretString},
    db,
    domain::{GroupId, GroupName, PlanningWeeks, UserId},
    services::{
        clock::{Clock, SystemClock},
        groups::{self, Group},
    },
};
use sha2::Sha256;
use sqlx::SqlitePool;
use tempfile::TempDir;
use url::form_urlencoded;

pub const TEST_BOT_TOKEN: &str = "123456:TEST-BOT-TOKEN";

pub struct TestDb {
    pub pool: SqlitePool,
    pub path: PathBuf,
    _dir: TempDir,
}

pub async fn test_db() -> TestDb {
    let dir = tempfile::tempdir().expect("create temp dir");
    let path = dir.path().join("data/app.db");
    let config = Config {
        database_path: path.clone(),
        ..Config::default()
    };
    let pool = db::connect(&config).await.expect("open test database");
    db::migrate(&pool).await.expect("apply migrations");
    TestDb {
        pool,
        path,
        _dir: dir,
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_millis() as i64
}

pub async fn seed_user(pool: &SqlitePool, telegram_id: i64) -> UserId {
    let now = now_ms();
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (telegram_id, first_name, created_at, updated_at)
         VALUES (?, ?, ?, ?)
         RETURNING id",
    )
    .bind(telegram_id)
    .bind("Тестовый участник")
    .bind(now)
    .bind(now)
    .fetch_one(pool)
    .await
    .expect("insert user");
    UserId::new(id).expect("positive user id")
}

pub async fn seed_group(pool: &SqlitePool, owner: UserId, name: &str) -> Group {
    seed_group_with_weeks(pool, owner, name, 1).await
}

pub async fn seed_group_with_weeks(
    pool: &SqlitePool,
    owner: UserId,
    name: &str,
    planning_weeks: u8,
) -> Group {
    seed_group_at(pool, owner, name, planning_weeks, current_monday_utc()).await
}

pub async fn seed_group_at(
    pool: &SqlitePool,
    owner: UserId,
    name: &str,
    planning_weeks: u8,
    plan_start_date: chrono::NaiveDate,
) -> Group {
    let name = GroupName::parse(name).expect("valid group name");
    let planning_weeks = PlanningWeeks::new(planning_weeks).expect("valid planning horizon");
    groups::create_with_owner(pool, &name, owner, planning_weeks, plan_start_date)
        .await
        .expect("create group")
}

fn current_monday_utc() -> chrono::NaiveDate {
    use chrono::{Datelike, Duration, Utc};
    let today = Utc::now().date_naive();
    today - Duration::days(i64::from(today.weekday().num_days_from_monday()))
}

pub async fn insert_preference(
    pool: &SqlitePool,
    group: GroupId,
    user: UserId,
    weekday: i64,
    start_minute: i64,
    end_minute: i64,
) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
    insert_preference_week(pool, group, user, 0, weekday, start_minute, end_minute).await
}

pub async fn insert_preference_week(
    pool: &SqlitePool,
    group: GroupId,
    user: UserId,
    week_index: i64,
    weekday: i64,
    start_minute: i64,
    end_minute: i64,
) -> Result<sqlx::sqlite::SqliteQueryResult, sqlx::Error> {
    sqlx::query(
        "INSERT INTO weekly_preferences
             (group_id, user_id, week_index, weekday, start_minute, end_minute)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(group.get())
    .bind(user.get())
    .bind(week_index)
    .bind(weekday)
    .bind(start_minute)
    .bind(end_minute)
    .execute(pool)
    .await
}

pub async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(pool)
        .await
        .expect("count")
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock after epoch")
        .as_secs() as i64
}

pub fn test_auth_settings() -> AuthSettings {
    AuthSettings {
        bot_token: Some(SecretString::new(TEST_BOT_TOKEN)),
        max_age: Duration::from_secs(3600),
    }
}

pub fn test_router(pool: &SqlitePool, auth: AuthSettings) -> axum::Router {
    test_router_with_clock(pool, auth, Arc::new(SystemClock))
}

pub fn test_router_with_clock(
    pool: &SqlitePool,
    auth: AuthSettings,
    clock: Arc<dyn Clock>,
) -> axum::Router {
    api::router(AppState {
        db: pool.clone(),
        auth,
        bot: None,
        clock,
        png: std::sync::Arc::new(api::PngCache::new()),
    })
}

pub async fn test_api() -> (axum::Router, TestDb) {
    let test_db = test_db().await;
    let router = test_router(&test_db.pool, test_auth_settings());
    (router, test_db)
}

/// Builds signed Telegram Mini App initData for API tests.
pub fn sign_init_data(token: &str, telegram_id: i64, auth_date: i64, first_name: &str) -> String {
    let user = format!(
        r#"{{"id":{telegram_id},"first_name":"{first_name}","last_name":"Тестов","username":"tester"}}"#
    );
    let fields = [
        ("auth_date", auth_date.to_string()),
        ("query_id", "AAH-test-query".to_owned()),
        ("user", user),
    ];

    let mut sorted: Vec<(&str, &str)> = fields
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    sorted.sort_by(|left, right| left.0.cmp(right.0));
    let data_check_string = sorted
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("\n");

    let mut key_mac = Hmac::<Sha256>::new_from_slice(b"WebAppData").unwrap();
    key_mac.update(token.as_bytes());
    let secret_key = key_mac.finalize().into_bytes();

    let mut mac = Hmac::<Sha256>::new_from_slice(&secret_key).unwrap();
    mac.update(data_check_string.as_bytes());
    let hash = hex::encode(mac.finalize().into_bytes());

    let mut serializer = form_urlencoded::Serializer::new(String::new());
    for (key, value) in &fields {
        serializer.append_pair(key, value);
    }
    serializer.append_pair("hash", &hash);
    serializer.finish()
}

pub fn auth_header(init_data: &str) -> String {
    format!("tma {init_data}")
}
