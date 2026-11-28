use chrono::NaiveDate;
use sqlx::{Connection, Executor, Sqlite, SqliteConnection, SqlitePool};

use crate::{
    db,
    domain::{
        GroupId, MAX_PLANNING_WEEKS, PlanningWeeks, PreferenceError, PreferenceInterval,
        SetupState, UserId, Weekday, normalize_intervals,
    },
};

/// One planned week of a member's local recurring availability.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekPreferences {
    pub week_index: u8,
    pub intervals: Vec<PreferenceInterval>,
    pub setup_completed_at: Option<i64>,
}

impl WeekPreferences {
    pub fn setup_state(&self) -> SetupState {
        SetupState::from_completed_at(self.setup_completed_at)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPreferences {
    pub group_id: GroupId,
    pub planning_weeks: PlanningWeeks,
    pub plan_start_date: NaiveDate,
    pub weeks: Vec<WeekPreferences>,
}

/// A single week's replacement input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeekUpdate {
    pub week_index: u8,
    pub intervals: Vec<PreferenceInterval>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedPreferences {
    pub group_id: GroupId,
    pub planning_weeks: PlanningWeeks,
    pub plan_start_date: NaiveDate,
    pub weeks: Vec<WeekPreferences>,
    /// True when any provided week's normalized interval list changed.
    pub changed: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum PreferencesError {
    #[error("group {0} is not available to this user")]
    NotAMember(GroupId),
    #[error("week {week_index} is outside the {planning_weeks}-week plan")]
    WeekOutOfRange { week_index: u8, planning_weeks: u8 },
    #[error("week {0} was provided more than once")]
    DuplicateWeek(u8),
    #[error(transparent)]
    Validation(#[from] PreferenceError),
    #[error("stored preference data is invalid: {0}")]
    CorruptData(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Loads the authenticated member's planned weeks.
pub async fn get_own(
    pool: &SqlitePool,
    user: UserId,
    group: GroupId,
) -> Result<MemberPreferences, PreferencesError> {
    get_for_member(pool, group, user).await
}

/// Loads a member's planned weeks for the editor or a read-only member view.
///
/// The caller is responsible for checking that the viewer is a member of the
/// group before calling this function.
pub async fn get_for_member(
    pool: &SqlitePool,
    group: GroupId,
    user: UserId,
) -> Result<MemberPreferences, PreferencesError> {
    let mut connection = pool.acquire().await?;
    let (planning_weeks, plan_start_date) = load_plan(&mut *connection, group, user).await?;
    let weeks = load_weeks(&mut connection, group, user, planning_weeks).await?;
    Ok(MemberPreferences {
        group_id: group,
        planning_weeks,
        plan_start_date,
        weeks,
    })
}

/// Replaces one or more planned weeks atomically.
///
/// An empty interval list is valid and marks that week completed; it never
/// clears a previously recorded completion time. A partial update leaves all
/// other weeks untouched. The member's overall `setup_completed_at` is set only
/// when every planned week has been saved at least once.
pub async fn replace(
    pool: &SqlitePool,
    user: UserId,
    group: GroupId,
    updates: Vec<WeekUpdate>,
) -> Result<SavedPreferences, PreferencesError> {
    let mut normalized_updates = Vec::with_capacity(updates.len());
    let mut seen = [false; 4];
    for update in updates {
        if usize::from(update.week_index) >= seen.len() {
            return Err(PreferencesError::WeekOutOfRange {
                week_index: update.week_index,
                planning_weeks: MAX_PLANNING_WEEKS,
            });
        }
        if seen[usize::from(update.week_index)] {
            return Err(PreferencesError::DuplicateWeek(update.week_index));
        }
        seen[usize::from(update.week_index)] = true;
        normalized_updates.push(WeekUpdate {
            week_index: update.week_index,
            intervals: normalize_intervals(update.intervals)?,
        });
    }

    let mut connection = pool.acquire().await?;
    let mut transaction = connection.begin_with(db::BEGIN_IMMEDIATE).await?;

    let (planning_weeks, plan_start_date) = load_plan(&mut *transaction, group, user).await?;
    for update in &normalized_updates {
        if !planning_weeks.contains(update.week_index) {
            return Err(PreferencesError::WeekOutOfRange {
                week_index: update.week_index,
                planning_weeks: planning_weeks.get(),
            });
        }
    }

    let mut changed = false;
    let now = super::now_millis();

    for update in &normalized_updates {
        let previous = load_intervals(&mut *transaction, group, user, update.week_index).await?;
        changed |= previous != update.intervals;

        sqlx::query(
            "DELETE FROM weekly_preferences
             WHERE group_id = ? AND user_id = ? AND week_index = ?",
        )
        .bind(group.get())
        .bind(user.get())
        .bind(i64::from(update.week_index))
        .execute(&mut *transaction)
        .await?;

        if !update.intervals.is_empty() {
            // Chunked so a full week of intervals never exceeds SQLite's bound
            // parameter limit on older builds.
            for chunk in update.intervals.chunks(100) {
                let mut insert = sqlx::QueryBuilder::new(
                    "INSERT INTO weekly_preferences
                         (group_id, user_id, week_index, weekday, start_minute, end_minute) ",
                );
                insert.push_values(chunk, |mut row, interval| {
                    row.push_bind(group.get())
                        .push_bind(user.get())
                        .push_bind(i64::from(update.week_index))
                        .push_bind(i64::from(interval.weekday().number()))
                        .push_bind(i64::from(interval.start_minute()))
                        .push_bind(i64::from(interval.end_minute()));
                });
                insert.build().execute(&mut *transaction).await?;
            }
        }

        // Keep the first completion time for this week; resaving never moves it.
        sqlx::query(
            "INSERT INTO member_week_setup
                 (group_id, user_id, week_index, setup_completed_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(group_id, user_id, week_index) DO NOTHING",
        )
        .bind(group.get())
        .bind(user.get())
        .bind(i64::from(update.week_index))
        .bind(now)
        .execute(&mut *transaction)
        .await?;
    }

    // Overall setup is complete only when every planned week has a saved state.
    sqlx::query(
        "UPDATE group_members
         SET setup_completed_at = COALESCE(setup_completed_at, ?)
         WHERE group_id = ? AND user_id = ?
           AND (SELECT COUNT(*) FROM member_week_setup mws
                WHERE mws.group_id = ? AND mws.user_id = ?) >= ?",
    )
    .bind(now)
    .bind(group.get())
    .bind(user.get())
    .bind(group.get())
    .bind(user.get())
    .bind(i64::from(planning_weeks.get()))
    .execute(&mut *transaction)
    .await?;

    let weeks = load_weeks(&mut transaction, group, user, planning_weeks).await?;

    transaction.commit().await?;

    Ok(SavedPreferences {
        group_id: group,
        planning_weeks,
        plan_start_date,
        weeks,
        changed,
    })
}

async fn load_plan<'e, E>(
    executor: E,
    group: GroupId,
    user: UserId,
) -> Result<(PlanningWeeks, NaiveDate), PreferencesError>
where
    E: Executor<'e, Database = Sqlite>,
{
    let raw: Option<(i64, String)> = sqlx::query_as(
        "SELECT g.planning_weeks, g.plan_start_date
         FROM group_members gm
         JOIN groups g ON g.id = gm.group_id
         WHERE gm.group_id = ? AND gm.user_id = ?",
    )
    .bind(group.get())
    .bind(user.get())
    .fetch_optional(executor)
    .await?;
    let Some((raw_weeks, raw_start)) = raw else {
        return Err(PreferencesError::NotAMember(group));
    };
    let value = u8::try_from(raw_weeks)
        .map_err(|_| PreferencesError::CorruptData("planning_weeks out of range".to_owned()))?;
    let planning_weeks = PlanningWeeks::new(value)
        .map_err(|error| PreferencesError::CorruptData(error.to_string()))?;
    let plan_start_date = NaiveDate::parse_from_str(&raw_start, "%Y-%m-%d")
        .map_err(|_| PreferencesError::CorruptData("invalid plan_start_date".to_owned()))?;
    Ok((planning_weeks, plan_start_date))
}

async fn load_weeks(
    executor: &mut SqliteConnection,
    group: GroupId,
    user: UserId,
    planning_weeks: PlanningWeeks,
) -> Result<Vec<WeekPreferences>, PreferencesError> {
    let setup_rows: Vec<SetupRow> = sqlx::query_as(
        "SELECT week_index, setup_completed_at
         FROM member_week_setup
         WHERE group_id = ? AND user_id = ?",
    )
    .bind(group.get())
    .bind(user.get())
    .fetch_all(&mut *executor)
    .await?;

    let mut setup = [None; 4];
    for row in setup_rows {
        let index = u8::try_from(row.week_index)
            .ok()
            .filter(|index| planning_weeks.contains(*index))
            .ok_or_else(|| PreferencesError::CorruptData("invalid week_index".to_owned()))?;
        setup[usize::from(index)] = Some(row.setup_completed_at);
    }

    let rows: Vec<IntervalRow> = sqlx::query_as(
        "SELECT week_index, weekday, start_minute, end_minute
         FROM weekly_preferences
         WHERE group_id = ? AND user_id = ?
         ORDER BY week_index, weekday, start_minute",
    )
    .bind(group.get())
    .bind(user.get())
    .fetch_all(&mut *executor)
    .await?;

    let mut by_week: [Vec<PreferenceInterval>; 4] = Default::default();
    for row in rows {
        let index = u8::try_from(row.week_index)
            .ok()
            .filter(|index| planning_weeks.contains(*index))
            .ok_or_else(|| PreferencesError::CorruptData("invalid week_index".to_owned()))?;
        let weekday = Weekday::from_db(row.weekday)
            .map_err(|error| PreferencesError::CorruptData(error.to_string()))?;
        let start = u16::try_from(row.start_minute)
            .map_err(|_| PreferencesError::CorruptData("start_minute out of range".to_owned()))?;
        let end = u16::try_from(row.end_minute)
            .map_err(|_| PreferencesError::CorruptData("end_minute out of range".to_owned()))?;
        by_week[usize::from(index)].push(
            PreferenceInterval::new(weekday, start, end)
                .map_err(|error| PreferencesError::CorruptData(error.to_string()))?,
        );
    }

    let mut weeks = Vec::with_capacity(usize::from(planning_weeks.get()));
    for index in planning_weeks.indices() {
        let intervals = normalize_intervals(std::mem::take(&mut by_week[usize::from(index)]))
            .map_err(|error| PreferencesError::CorruptData(error.to_string()))?;
        weeks.push(WeekPreferences {
            week_index: index,
            intervals,
            setup_completed_at: setup[usize::from(index)],
        });
    }

    Ok(weeks)
}

async fn load_intervals<'e, E>(
    executor: E,
    group: GroupId,
    user: UserId,
    week_index: u8,
) -> Result<Vec<PreferenceInterval>, PreferencesError>
where
    E: Executor<'e, Database = Sqlite>,
{
    let rows: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT weekday, start_minute, end_minute
         FROM weekly_preferences
         WHERE group_id = ? AND user_id = ? AND week_index = ?
         ORDER BY weekday, start_minute",
    )
    .bind(group.get())
    .bind(user.get())
    .bind(i64::from(week_index))
    .fetch_all(executor)
    .await?;

    let mut intervals = Vec::with_capacity(rows.len());
    for (weekday, start_minute, end_minute) in rows {
        let weekday = Weekday::from_db(weekday)
            .map_err(|error| PreferencesError::CorruptData(error.to_string()))?;
        let start = u16::try_from(start_minute)
            .map_err(|_| PreferencesError::CorruptData("start_minute out of range".to_owned()))?;
        let end = u16::try_from(end_minute)
            .map_err(|_| PreferencesError::CorruptData("end_minute out of range".to_owned()))?;
        intervals.push(
            PreferenceInterval::new(weekday, start, end)
                .map_err(|error| PreferencesError::CorruptData(error.to_string()))?,
        );
    }

    normalize_intervals(intervals).map_err(|error| PreferencesError::CorruptData(error.to_string()))
}

#[derive(Debug, sqlx::FromRow)]
struct SetupRow {
    week_index: i64,
    setup_completed_at: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct IntervalRow {
    week_index: i64,
    weekday: i64,
    start_minute: i64,
    end_minute: i64,
}
