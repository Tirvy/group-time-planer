mod common;

use common::*;
use raid_scheduler_backend::{
    domain::{PreferenceError, PreferenceInterval, Weekday},
    services::preferences::{self, PreferencesError, WeekUpdate},
};

fn interval(weekday: Weekday, start: u16, end: u16) -> PreferenceInterval {
    PreferenceInterval::new(weekday, start, end).unwrap()
}

fn week(week_index: u8, intervals: Vec<PreferenceInterval>) -> WeekUpdate {
    WeekUpdate {
        week_index,
        intervals,
    }
}

#[tokio::test]
async fn pending_member_can_save_an_empty_week_and_become_completed() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_001).await;
    let group = seed_group(&test_db.pool, owner, "Пустой календарь").await;

    let initial = preferences::get_own(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert_eq!(initial.planning_weeks.get(), 1);
    assert!(initial.weeks[0].intervals.is_empty());
    assert!(initial.weeks[0].setup_state().is_pending());

    let saved = preferences::replace(&test_db.pool, owner, group.id, vec![week(0, Vec::new())])
        .await
        .unwrap();
    assert!(saved.weeks[0].intervals.is_empty());
    assert!(saved.weeks[0].setup_completed_at.is_some());
    assert!(!saved.changed, "empty stayed empty");

    let after = preferences::get_own(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert!(after.weeks[0].intervals.is_empty());
    assert!(
        !after.weeks[0].setup_state().is_pending(),
        "completed-empty is not pending"
    );
}

#[tokio::test]
async fn intervals_are_stored_per_week_and_replaced_atomically() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_101).await;
    let group = seed_group_with_weeks(&test_db.pool, owner, "Замена", 3).await;

    let saved = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(
            0,
            vec![
                interval(Weekday::Wednesday, 660, 720),
                interval(Weekday::Monday, 600, 660),
            ],
        )],
    )
    .await
    .unwrap();

    assert!(saved.changed);
    assert_eq!(saved.weeks[0].intervals.len(), 2);
    assert_eq!(saved.weeks[0].intervals[0].weekday(), Weekday::Monday);
    assert_eq!(saved.weeks[0].intervals[1].weekday(), Weekday::Wednesday);
    assert!(saved.weeks[0].setup_completed_at.is_some());
    assert!(saved.weeks[1].setup_completed_at.is_none());
    assert!(
        saved.weeks[1].setup_state().is_pending(),
        "other weeks stay pending"
    );

    let stored: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT week_index, weekday, start_minute
         FROM weekly_preferences WHERE group_id = ? AND user_id = ?
         ORDER BY week_index, weekday, start_minute",
    )
    .bind(group.id.get())
    .bind(owner.get())
    .fetch_all(&test_db.pool)
    .await
    .unwrap();
    assert_eq!(
        stored,
        vec![(0, 1, 600), (0, 3, 660)],
        "rows are sorted and tagged with week 0"
    );

    // Saving week 2 replaces only that week and leaves week 1 intact.
    let second = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(1, vec![interval(Weekday::Friday, 1200, 1260)])],
    )
    .await
    .unwrap();
    assert!(second.changed);
    assert_eq!(second.weeks[0].intervals.len(), 2);
    assert_eq!(second.weeks[1].intervals.len(), 1);

    let unchanged = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(1, vec![interval(Weekday::Friday, 1200, 1260)])],
    )
    .await
    .unwrap();
    assert!(!unchanged.changed);
}

#[tokio::test]
async fn overall_setup_completes_only_after_every_planned_week_is_saved() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_151).await;
    let group = seed_group_with_weeks(&test_db.pool, owner, "Все недели", 2).await;

    let first = preferences::replace(&test_db.pool, owner, group.id, vec![week(0, Vec::new())])
        .await
        .unwrap();
    assert!(first.weeks[0].setup_completed_at.is_some());
    assert!(first.weeks[1].setup_completed_at.is_none());
    assert!(
        group_setup_completed_at(&test_db.pool, group.id, owner)
            .await
            .is_none(),
        "overall setup is pending while one week is missing"
    );

    let second = preferences::replace(&test_db.pool, owner, group.id, vec![week(1, Vec::new())])
        .await
        .unwrap();
    assert!(second.weeks[1].setup_completed_at.is_some());
    assert!(
        group_setup_completed_at(&test_db.pool, group.id, owner)
            .await
            .is_some(),
        "overall setup completes when all weeks are saved"
    );
}

#[tokio::test]
async fn invalid_or_overlapping_intervals_do_not_touch_storage() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_201).await;
    let group = seed_group(&test_db.pool, owner, "Валидация").await;

    let error = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(
            0,
            vec![
                interval(Weekday::Monday, 600, 660),
                interval(Weekday::Monday, 630, 690),
            ],
        )],
    )
    .await
    .expect_err("overlap must be rejected");
    assert!(matches!(
        error,
        PreferencesError::Validation(PreferenceError::Overlap(Weekday::Monday))
    ));

    assert_eq!(
        count(&test_db.pool, "SELECT COUNT(*) FROM weekly_preferences").await,
        0
    );
    assert!(
        group_setup_completed_at(&test_db.pool, group.id, owner)
            .await
            .is_none(),
        "failed save must not mark setup complete"
    );
}

#[tokio::test]
async fn rejects_weeks_outside_the_group_plan_and_duplicate_weeks() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_251).await;
    let group = seed_group_with_weeks(&test_db.pool, owner, "Горизонт", 2).await;

    let out_of_range =
        preferences::replace(&test_db.pool, owner, group.id, vec![week(2, Vec::new())])
            .await
            .expect_err("week 3 must be rejected for a two-week plan");
    assert!(matches!(
        out_of_range,
        PreferencesError::WeekOutOfRange { week_index: 2, .. }
    ));

    let duplicate = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(0, Vec::new()), week(0, Vec::new())],
    )
    .await
    .expect_err("duplicate weeks must be rejected");
    assert!(matches!(duplicate, PreferencesError::DuplicateWeek(0)));
}

#[tokio::test]
async fn setup_completion_time_is_preserved_across_saves() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_301).await;
    let group = seed_group(&test_db.pool, owner, "Время настройки").await;

    let first = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(0, vec![interval(Weekday::Monday, 600, 660)])],
    )
    .await
    .unwrap();
    let completed_at = first.weeks[0].setup_completed_at.unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let second = preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(0, vec![interval(Weekday::Tuesday, 690, 750)])],
    )
    .await
    .unwrap();

    assert_eq!(second.weeks[0].setup_completed_at, Some(completed_at));
}

#[tokio::test]
async fn only_members_can_read_or_replace_preferences() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_401).await;
    let outsider = seed_user(&test_db.pool, 30_402).await;
    let group = seed_group(&test_db.pool, owner, "Доступ").await;

    let error = preferences::get_own(&test_db.pool, outsider, group.id)
        .await
        .expect_err("outsider cannot read");
    assert!(matches!(error, PreferencesError::NotAMember(_)));

    let error = preferences::replace(&test_db.pool, outsider, group.id, vec![week(0, Vec::new())])
        .await
        .expect_err("outsider cannot write");
    assert!(matches!(error, PreferencesError::NotAMember(_)));
}

#[tokio::test]
async fn clearing_a_week_keeps_its_setup_completed() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 30_501).await;
    let group = seed_group(&test_db.pool, owner, "Очистка").await;

    preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(0, vec![interval(Weekday::Sunday, 0, 1440)])],
    )
    .await
    .unwrap();

    let cleared = preferences::replace(&test_db.pool, owner, group.id, vec![week(0, Vec::new())])
        .await
        .unwrap();
    assert!(cleared.changed);
    assert!(cleared.weeks[0].intervals.is_empty());
    assert!(cleared.weeks[0].setup_completed_at.is_some());

    let after = preferences::get_own(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert!(after.weeks[0].intervals.is_empty());
    assert!(!after.weeks[0].setup_state().is_pending());
}

async fn group_setup_completed_at(
    pool: &sqlx::SqlitePool,
    group: raid_scheduler_backend::domain::GroupId,
    user: raid_scheduler_backend::domain::UserId,
) -> Option<i64> {
    sqlx::query_scalar(
        "SELECT setup_completed_at FROM group_members WHERE group_id = ? AND user_id = ?",
    )
    .bind(group.get())
    .bind(user.get())
    .fetch_one(pool)
    .await
    .unwrap()
}
