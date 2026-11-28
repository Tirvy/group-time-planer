use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate};
use sqlx::{Connection, SqlitePool};

use crate::{
    db,
    domain::{
        GroupId, GroupName, MEMBER_COLORS, MemberRole, PlanningWeeks, SetupState, TelegramId,
        UserId,
    },
    services::timezone,
};

/// A group with its owner relationship resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub name: GroupName,
    pub owner_user_id: UserId,
    pub planning_weeks: PlanningWeeks,
    pub plan_start_date: NaiveDate,
    pub created_at: i64,
    pub updated_at: i64,
}
/// Group data as seen by one member, including their role and setup state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupSummary {
    pub id: GroupId,
    pub name: GroupName,
    pub role: MemberRole,
    /// Stable color of the viewer's membership in this group.
    pub color: String,
    pub member_count: i64,
    pub planning_weeks: PlanningWeeks,
    pub plan_start_date: NaiveDate,
    pub setup_completed_at: Option<i64>,
}

impl GroupSummary {
    pub fn setup_state(&self) -> SetupState {
        SetupState::from_completed_at(self.setup_completed_at)
    }

    pub fn is_owner(&self) -> bool {
        self.role.is_owner()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum GroupError {
    #[error("user {0} does not exist")]
    UserNotFound(UserId),
    #[error("group {0} does not exist")]
    GroupNotFound(GroupId),
    #[error("group {0} is not available to this user")]
    NotAMember(GroupId),
    #[error("user {0} is not the owner of this group")]
    NotOwner(UserId),
    #[error("target user {0} is not a member of this group")]
    TargetNotMember(UserId),
    #[error("ownership cannot be transferred to the current owner")]
    InvalidTransferTarget,
    #[error("database returned an invalid group id")]
    InvalidGroupId,
    #[error("a planning period must start on Monday")]
    InvalidPlanStart,
    #[error(transparent)]
    Time(#[from] timezone::TimeError),
    #[error("stored group data is invalid: {0}")]
    CorruptData(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Creates a group and its owner membership in one write transaction.
///
/// The owner is the first member and starts with `setup_pending`. The 20-member
/// cap therefore includes the owner.
pub async fn create_with_owner(
    pool: &SqlitePool,
    name: &GroupName,
    owner: UserId,
    planning_weeks: PlanningWeeks,
    plan_start_date: NaiveDate,
) -> Result<Group, GroupError> {
    ensure_monday(plan_start_date)?;

    let mut connection = pool.acquire().await?;
    let mut transaction = connection.begin_with(db::BEGIN_IMMEDIATE).await?;

    let owner_exists: Option<i64> = sqlx::query_scalar("SELECT id FROM users WHERE id = ?")
        .bind(owner.get())
        .fetch_optional(&mut *transaction)
        .await?;
    if owner_exists.is_none() {
        return Err(GroupError::UserNotFound(owner));
    }

    let now = super::now_millis();
    let group_id_raw: i64 = sqlx::query_scalar(
        "INSERT INTO groups
             (name, owner_user_id, planning_weeks, plan_start_date, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         RETURNING id",
    )
    .bind(name.as_str())
    .bind(owner.get())
    .bind(i64::from(planning_weeks.get()))
    .bind(format_date(plan_start_date))
    .bind(now)
    .bind(now)
    .fetch_one(&mut *transaction)
    .await?;

    sqlx::query(
        "INSERT INTO group_members
             (group_id, user_id, role, color, setup_completed_at, joined_at)
         VALUES (?, ?, ?, ?, NULL, ?)",
    )
    .bind(group_id_raw)
    .bind(owner.get())
    .bind(MemberRole::Owner.as_db())
    .bind(MEMBER_COLORS[0])
    .bind(now)
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;

    let id = GroupId::new(group_id_raw).map_err(|_| GroupError::InvalidGroupId)?;
    Ok(Group {
        id,
        name: name.clone(),
        owner_user_id: owner,
        planning_weeks,
        plan_start_date,
        created_at: now,
        updated_at: now,
    })
}

/// Lists every group the user belongs to, with the owner's groups first.
///
/// A user may be a member of multiple groups; preferences and setup state are
/// independent per group.
#[derive(Debug, sqlx::FromRow)]
struct SummaryRow {
    id: i64,
    name: String,
    role: String,
    color: String,
    planning_weeks: i64,
    plan_start_date: String,
    setup_completed_at: Option<i64>,
    member_count: i64,
}

pub async fn list_for_user(
    pool: &SqlitePool,
    user: UserId,
) -> Result<Vec<GroupSummary>, GroupError> {
    let rows: Vec<SummaryRow> = sqlx::query_as(
        "SELECT g.id,
                g.name,
                gm.role,
                gm.color,
                g.planning_weeks,
                g.plan_start_date,
                gm.setup_completed_at,
                (SELECT COUNT(*) FROM group_members m WHERE m.group_id = g.id) AS member_count
         FROM group_members gm
         JOIN groups g ON g.id = gm.group_id
         WHERE gm.user_id = ?
         ORDER BY CASE gm.role WHEN 'owner' THEN 0 ELSE 1 END,
                  gm.joined_at ASC,
                  g.id ASC",
    )
    .bind(user.get())
    .fetch_all(pool)
    .await?;

    rows.into_iter().map(summary_from_row).collect()
}

/// Returns one group only if the user is a current member.
///
/// Used when accepting a selection callback: group IDs from callback data are
/// never trusted without a fresh membership check.
pub async fn get_for_user(
    pool: &SqlitePool,
    user: UserId,
    group: GroupId,
) -> Result<GroupSummary, GroupError> {
    let row: Option<SummaryRow> = sqlx::query_as(
        "SELECT g.id,
                g.name,
                gm.role,
                gm.color,
                g.planning_weeks,
                g.plan_start_date,
                gm.setup_completed_at,
                (SELECT COUNT(*) FROM group_members m WHERE m.group_id = g.id) AS member_count
         FROM group_members gm
         JOIN groups g ON g.id = gm.group_id
         WHERE gm.user_id = ? AND g.id = ?",
    )
    .bind(user.get())
    .bind(group.get())
    .fetch_optional(pool)
    .await?;

    match row {
        Some(row) => summary_from_row(row),
        None => Err(GroupError::NotAMember(group)),
    }
}

fn summary_from_row(row: SummaryRow) -> Result<GroupSummary, GroupError> {
    let id = GroupId::new(row.id).map_err(|_| GroupError::InvalidGroupId)?;
    let name =
        GroupName::parse(&row.name).map_err(|error| GroupError::CorruptData(error.to_string()))?;
    let role = MemberRole::from_db(&row.role)
        .map_err(|error| GroupError::CorruptData(error.to_string()))?;
    let planning_weeks = u8::try_from(row.planning_weeks)
        .ok()
        .and_then(|value| PlanningWeeks::new(value).ok())
        .ok_or_else(|| GroupError::CorruptData("invalid planning_weeks".to_owned()))?;
    let plan_start_date = parse_date(&row.plan_start_date)?;
    Ok(GroupSummary {
        id,
        name,
        role,
        color: row.color,
        member_count: row.member_count,
        planning_weeks,
        plan_start_date,
        setup_completed_at: row.setup_completed_at,
    })
}

#[derive(Debug, sqlx::FromRow)]
struct OwnerRow {
    name: String,
    owner_user_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipTransfer {
    pub group_id: GroupId,
    pub group_name: String,
    pub new_owner: UserId,
}

/// Transfers ownership to an existing member and keeps the previous owner as a
/// regular member. Both role updates and the group record change atomically.
pub async fn transfer_ownership(
    pool: &SqlitePool,
    actor: UserId,
    group: GroupId,
    target: UserId,
) -> Result<OwnershipTransfer, GroupError> {
    if actor == target {
        return Err(GroupError::InvalidTransferTarget);
    }

    let mut connection = pool.acquire().await?;
    let mut transaction = connection.begin_with(db::BEGIN_IMMEDIATE).await?;

    let group_row: Option<OwnerRow> =
        sqlx::query_as("SELECT name, owner_user_id FROM groups WHERE id = ?")
            .bind(group.get())
            .fetch_optional(&mut *transaction)
            .await?;
    let Some(OwnerRow {
        name: group_name,
        owner_user_id: owner_raw,
    }) = group_row
    else {
        return Err(GroupError::GroupNotFound(group));
    };
    if owner_raw != actor.get() {
        return Err(GroupError::NotOwner(actor));
    }

    let target_membership: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM group_members WHERE group_id = ? AND user_id = ?")
            .bind(group.get())
            .bind(target.get())
            .fetch_optional(&mut *transaction)
            .await?;
    if target_membership.is_none() {
        return Err(GroupError::TargetNotMember(target));
    }

    // Drop the old owner first so the partial unique owner index stays valid.
    sqlx::query("UPDATE group_members SET role = 'member' WHERE group_id = ? AND user_id = ?")
        .bind(group.get())
        .bind(actor.get())
        .execute(&mut *transaction)
        .await?;

    sqlx::query("UPDATE group_members SET role = 'owner' WHERE group_id = ? AND user_id = ?")
        .bind(group.get())
        .bind(target.get())
        .execute(&mut *transaction)
        .await?;

    sqlx::query("UPDATE groups SET owner_user_id = ?, updated_at = ? WHERE id = ?")
        .bind(target.get())
        .bind(super::now_millis())
        .bind(group.get())
        .execute(&mut *transaction)
        .await?;

    transaction.commit().await?;

    Ok(OwnershipTransfer {
        group_id: group,
        group_name,
        new_owner: target,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedGroup {
    pub group_id: GroupId,
    pub group_name: String,
    /// Captured before deletion for best-effort notifications.
    pub member_telegram_ids: Vec<TelegramId>,
}

/// Deletes a group and all dependent data by cascade. Owner only.
pub async fn delete_group(
    pool: &SqlitePool,
    actor: UserId,
    group: GroupId,
) -> Result<DeletedGroup, GroupError> {
    let mut connection = pool.acquire().await?;
    let mut transaction = connection.begin_with(db::BEGIN_IMMEDIATE).await?;

    let group_row: Option<OwnerRow> =
        sqlx::query_as("SELECT name, owner_user_id FROM groups WHERE id = ?")
            .bind(group.get())
            .fetch_optional(&mut *transaction)
            .await?;
    let Some(OwnerRow {
        name: group_name,
        owner_user_id: owner_raw,
    }) = group_row
    else {
        return Err(GroupError::GroupNotFound(group));
    };
    if owner_raw != actor.get() {
        return Err(GroupError::NotOwner(actor));
    }

    let raw_telegram_ids: Vec<i64> = sqlx::query_scalar(
        "SELECT u.telegram_id
         FROM group_members m
         JOIN users u ON u.id = m.user_id
         WHERE m.group_id = ?",
    )
    .bind(group.get())
    .fetch_all(&mut *transaction)
    .await?;

    let mut member_telegram_ids = Vec::with_capacity(raw_telegram_ids.len());
    for raw in raw_telegram_ids {
        member_telegram_ids.push(
            TelegramId::new(raw).map_err(|error| GroupError::CorruptData(error.to_string()))?,
        );
    }

    sqlx::query("DELETE FROM groups WHERE id = ?")
        .bind(group.get())
        .execute(&mut *transaction)
        .await?;

    transaction.commit().await?;

    Ok(DeletedGroup {
        group_id: group,
        group_name,
        member_telegram_ids,
    })
}

/// Resolves the current owner's Telegram ID for best-effort notifications.
pub async fn owner_telegram_id(
    pool: &SqlitePool,
    group: GroupId,
) -> Result<Option<TelegramId>, GroupError> {
    let raw: Option<i64> = sqlx::query_scalar(
        "SELECT u.telegram_id
         FROM groups g
         JOIN users u ON u.id = g.owner_user_id
         WHERE g.id = ?",
    )
    .bind(group.get())
    .fetch_optional(pool)
    .await?;

    match raw {
        Some(value) => {
            Ok(Some(TelegramId::new(value).map_err(|error| {
                GroupError::CorruptData(error.to_string())
            })?))
        }
        None => Ok(None),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplannedGroup {
    pub group_id: GroupId,
    pub group_name: String,
    pub planning_weeks: PlanningWeeks,
    pub plan_start_date: NaiveDate,
    pub previous_planning_weeks: PlanningWeeks,
    pub previous_plan_start_date: NaiveDate,
}

#[derive(Debug, sqlx::FromRow)]
struct PlanRow {
    name: String,
    owner_user_id: i64,
    planning_weeks: i64,
    plan_start_date: String,
}

#[derive(Debug, sqlx::FromRow)]
struct OldSetupRow {
    user_id: i64,
    week_index: i64,
    setup_completed_at: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct OldIntervalRow {
    user_id: i64,
    week_index: i64,
    weekday: i64,
    start_minute: i64,
    end_minute: i64,
}

type RawInterval = (i64, i64, i64);
type UserIntervals = HashMap<i64, BTreeMap<u8, Vec<RawInterval>>>;
type UserSetups = HashMap<i64, BTreeMap<u8, i64>>;

/// Re-anchors the plan to a new Monday and keeps availability by date.
///
/// Weeks whose dates overlap keep both intervals and per-week setup. New weeks
/// outside the old date range receive the member's latest saved pattern as an
/// unsaved draft (intervals but no setup row), so extending a plan does not
/// force members to start from an empty grid.
///
/// The member's overall `setup_completed_at` is recomputed: adding weeks can
/// return it to pending until every new week has been saved.
pub async fn replan(
    pool: &SqlitePool,
    actor: UserId,
    group: GroupId,
    planning_weeks: PlanningWeeks,
    plan_start_date: NaiveDate,
) -> Result<ReplannedGroup, GroupError> {
    ensure_monday(plan_start_date)?;

    let mut connection = pool.acquire().await?;
    let mut transaction = connection.begin_with(db::BEGIN_IMMEDIATE).await?;

    let plan: Option<PlanRow> = sqlx::query_as(
        "SELECT name, owner_user_id, planning_weeks, plan_start_date
         FROM groups WHERE id = ?",
    )
    .bind(group.get())
    .fetch_optional(&mut *transaction)
    .await?;
    let Some(plan) = plan else {
        return Err(GroupError::GroupNotFound(group));
    };
    if plan.owner_user_id != actor.get() {
        return Err(GroupError::NotOwner(actor));
    }

    let previous_planning_weeks = u8::try_from(plan.planning_weeks)
        .ok()
        .and_then(|value| PlanningWeeks::new(value).ok())
        .ok_or_else(|| GroupError::CorruptData("invalid planning_weeks".to_owned()))?;
    let previous_plan_start_date = parse_date(&plan.plan_start_date)?;

    let setup_rows: Vec<OldSetupRow> = sqlx::query_as(
        "SELECT user_id, week_index, setup_completed_at
         FROM member_week_setup WHERE group_id = ?",
    )
    .bind(group.get())
    .fetch_all(&mut *transaction)
    .await?;
    let interval_rows: Vec<OldIntervalRow> = sqlx::query_as(
        "SELECT user_id, week_index, weekday, start_minute, end_minute
         FROM weekly_preferences WHERE group_id = ?
         ORDER BY user_id, week_index, weekday, start_minute",
    )
    .bind(group.get())
    .fetch_all(&mut *transaction)
    .await?;

    let mut intervals: UserIntervals = HashMap::new();
    let mut setups: UserSetups = HashMap::new();
    let mut users: BTreeSet<i64> = BTreeSet::new();

    for row in setup_rows {
        let week_index = u8::try_from(row.week_index)
            .map_err(|_| GroupError::CorruptData("invalid week_index".to_owned()))?;
        users.insert(row.user_id);
        setups
            .entry(row.user_id)
            .or_default()
            .insert(week_index, row.setup_completed_at);
    }
    for row in interval_rows {
        let week_index = u8::try_from(row.week_index)
            .map_err(|_| GroupError::CorruptData("invalid week_index".to_owned()))?;
        users.insert(row.user_id);
        intervals
            .entry(row.user_id)
            .or_default()
            .entry(week_index)
            .or_default()
            .push((row.weekday, row.start_minute, row.end_minute));
    }

    let mut old_dates: HashMap<NaiveDate, u8> = HashMap::new();
    for index in 0..previous_planning_weeks.get() {
        old_dates.insert(
            timezone::planned_week_start(previous_plan_start_date, index)?,
            index,
        );
    }

    sqlx::query("DELETE FROM weekly_preferences WHERE group_id = ?")
        .bind(group.get())
        .execute(&mut *transaction)
        .await?;
    sqlx::query("DELETE FROM member_week_setup WHERE group_id = ?")
        .bind(group.get())
        .execute(&mut *transaction)
        .await?;

    let now = super::now_millis();

    for user_id in users {
        let user_intervals = intervals.remove(&user_id).unwrap_or_default();
        let user_setups = setups.remove(&user_id).unwrap_or_default();
        // The latest week with any saved data is the fallback pattern for new
        // dates beyond the old plan.
        let pattern_source = user_intervals
            .keys()
            .chain(user_setups.keys())
            .max()
            .copied();

        for new_index in 0..planning_weeks.get() {
            let new_date = timezone::planned_week_start(plan_start_date, new_index)?;
            let exact_source = old_dates.get(&new_date).copied();
            let source = match exact_source {
                Some(index) => Some(index),
                None => pattern_source,
            };
            let Some(source) = source else {
                continue;
            };

            if let Some(source_intervals) = user_intervals.get(&source) {
                for chunk in source_intervals.chunks(100) {
                    let mut insert = sqlx::QueryBuilder::new(
                        "INSERT INTO weekly_preferences
                             (group_id, user_id, week_index, weekday, start_minute, end_minute) ",
                    );
                    insert.push_values(chunk, |mut row, (weekday, start_minute, end_minute)| {
                        row.push_bind(group.get())
                            .push_bind(user_id)
                            .push_bind(i64::from(new_index))
                            .push_bind(*weekday)
                            .push_bind(*start_minute)
                            .push_bind(*end_minute);
                    });
                    insert.build().execute(&mut *transaction).await?;
                }
            }

            if exact_source == Some(source)
                && let Some(completed_at) = user_setups.get(&source)
            {
                sqlx::query(
                    "INSERT INTO member_week_setup
                         (group_id, user_id, week_index, setup_completed_at)
                     VALUES (?, ?, ?, ?)",
                )
                .bind(group.get())
                .bind(user_id)
                .bind(i64::from(new_index))
                .bind(completed_at)
                .execute(&mut *transaction)
                .await?;
            }
        }
    }

    sqlx::query(
        "UPDATE group_members
         SET setup_completed_at = CASE
             WHEN (SELECT COUNT(*) FROM member_week_setup mws
                   WHERE mws.group_id = group_members.group_id
                     AND mws.user_id = group_members.user_id) >= ?
             THEN COALESCE(setup_completed_at, ?)
             ELSE NULL
         END
         WHERE group_id = ?",
    )
    .bind(i64::from(planning_weeks.get()))
    .bind(now)
    .bind(group.get())
    .execute(&mut *transaction)
    .await?;

    sqlx::query(
        "UPDATE groups
         SET planning_weeks = ?, plan_start_date = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(i64::from(planning_weeks.get()))
    .bind(format_date(plan_start_date))
    .bind(now)
    .bind(group.get())
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;

    Ok(ReplannedGroup {
        group_id: group,
        group_name: plan.name,
        planning_weeks,
        plan_start_date,
        previous_planning_weeks,
        previous_plan_start_date,
    })
}

fn ensure_monday(date: NaiveDate) -> Result<(), GroupError> {
    if date.weekday() == chrono::Weekday::Mon {
        Ok(())
    } else {
        Err(GroupError::InvalidPlanStart)
    }
}

fn format_date(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn parse_date(raw: &str) -> Result<NaiveDate, GroupError> {
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .map_err(|_| GroupError::CorruptData("invalid plan_start_date".to_owned()))
}
