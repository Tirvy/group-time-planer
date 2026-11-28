mod common;

use chrono::NaiveDate;
use common::*;
use raid_scheduler_backend::{
    domain::{PlanningWeeks, PreferenceInterval, Weekday},
    services::{
        groups::{self, GroupError},
        preferences::{self, WeekUpdate},
    },
};

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).unwrap()
}

fn interval(weekday: Weekday, start: u16, end: u16) -> PreferenceInterval {
    PreferenceInterval::new(weekday, start, end).unwrap()
}

fn week(week_index: u8, intervals: Vec<PreferenceInterval>) -> WeekUpdate {
    WeekUpdate {
        week_index,
        intervals,
    }
}

async fn overall_setup(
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

#[tokio::test]
async fn replan_preserves_overlapping_weeks_and_copies_the_latest_pattern() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 81_001).await;
    let group = seed_group_at(&test_db.pool, owner, "Перенос", 2, date(2026, 11, 16)).await;

    preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(0, vec![interval(Weekday::Monday, 19 * 60, 22 * 60)])],
    )
    .await
    .unwrap();
    preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(
            1,
            vec![interval(Weekday::Wednesday, 18 * 60, 20 * 60)],
        )],
    )
    .await
    .unwrap();

    let replanned = groups::replan(
        &test_db.pool,
        owner,
        group.id,
        PlanningWeeks::new(4).unwrap(),
        date(2026, 11, 23),
    )
    .await
    .unwrap();

    assert_eq!(replanned.previous_planning_weeks.get(), 2);
    assert_eq!(replanned.planning_weeks.get(), 4);
    assert_eq!(replanned.plan_start_date, date(2026, 11, 23));

    let summary = groups::get_for_user(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert_eq!(summary.planning_weeks.get(), 4);
    assert_eq!(summary.plan_start_date, date(2026, 11, 23));

    let prefs = preferences::get_own(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert_eq!(prefs.weeks.len(), 4);

    // New week 0 is the old week 1 by date: intervals and setup survive.
    assert!(prefs.weeks[0].setup_completed_at.is_some());
    assert_eq!(prefs.weeks[0].intervals[0].weekday(), Weekday::Wednesday);
    assert_eq!(prefs.weeks[0].intervals[0].start_minute(), 18 * 60);

    // New weeks beyond the old range get the latest pattern as a draft.
    for week_index in 1..=3 {
        let week = &prefs.weeks[week_index];
        assert!(
            week.setup_completed_at.is_none(),
            "copied weeks must stay pending"
        );
        assert_eq!(week.intervals[0].weekday(), Weekday::Wednesday);
        assert_eq!(week.intervals[0].start_minute(), 18 * 60);
    }

    assert!(
        overall_setup(&test_db.pool, group.id, owner)
            .await
            .is_none(),
        "overall setup returns to pending while new weeks are unsaved"
    );
}

#[tokio::test]
async fn replan_uses_the_latest_pattern_when_every_old_week_has_passed() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 81_101).await;
    let group = seed_group_at(
        &test_db.pool,
        owner,
        "Прошедший период",
        2,
        date(2026, 11, 16),
    )
    .await;

    preferences::replace(
        &test_db.pool,
        owner,
        group.id,
        vec![week(1, vec![interval(Weekday::Friday, 20 * 60, 23 * 60)])],
    )
    .await
    .unwrap();

    groups::replan(
        &test_db.pool,
        owner,
        group.id,
        PlanningWeeks::new(2).unwrap(),
        date(2026, 11, 30),
    )
    .await
    .unwrap();

    let prefs = preferences::get_own(&test_db.pool, owner, group.id)
        .await
        .unwrap();
    assert_eq!(prefs.weeks.len(), 2);
    for week in &prefs.weeks {
        assert!(week.setup_completed_at.is_none());
        assert_eq!(week.intervals[0].weekday(), Weekday::Friday);
        assert_eq!(week.intervals[0].start_minute(), 20 * 60);
    }
}

#[tokio::test]
async fn replan_is_owner_only_and_requires_a_monday() {
    let test_db = test_db().await;
    let owner = seed_user(&test_db.pool, 81_201).await;
    let outsider = seed_user(&test_db.pool, 81_202).await;
    let group = seed_group_at(&test_db.pool, owner, "Права", 1, date(2026, 11, 16)).await;

    let not_owner = groups::replan(
        &test_db.pool,
        outsider,
        group.id,
        PlanningWeeks::new(2).unwrap(),
        date(2026, 11, 23),
    )
    .await
    .expect_err("non-owner cannot re-plan");
    assert!(matches!(not_owner, GroupError::NotOwner(_)));

    let bad_start = groups::replan(
        &test_db.pool,
        owner,
        group.id,
        PlanningWeeks::new(2).unwrap(),
        date(2026, 11, 24),
    )
    .await
    .expect_err("period must start on Monday");
    assert!(matches!(bad_start, GroupError::InvalidPlanStart));
}
