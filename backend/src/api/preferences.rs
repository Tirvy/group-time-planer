use axum::{
    Json,
    extract::{Path, State},
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::{
    api::{AppState, error::ApiError},
    auth::extractor::AuthenticatedUser,
    bot::{notifications, texts},
    domain::{GroupId, IanaTimezone, PlanningWeeks, PreferenceInterval, Weekday},
    services::{
        groups::{self, GroupError},
        preferences::{
            self, MemberPreferences, PreferencesError, SavedPreferences, WeekPreferences,
            WeekUpdate,
        },
        timezone::{self, TimeError},
    },
};

const MAX_WEEKS: usize = 4;
const MAX_INTERVALS_PER_WEEK: usize = 336;

#[derive(Debug, Serialize, Deserialize, ts_rs::TS)]
#[ts(export, export_to = "../../frontend/src/types/generated/")]
pub struct IntervalDto {
    pub weekday: u8,
    pub start_minute: u16,
    pub end_minute: u16,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export, export_to = "../../frontend/src/types/generated/")]
pub struct WeekPreferencesDto {
    pub week_index: u8,
    pub start_date: String,
    pub end_date: String,
    pub setup_completed: bool,
    pub intervals: Vec<IntervalDto>,
}

#[derive(Debug, Serialize, ts_rs::TS)]
#[ts(export, export_to = "../../frontend/src/types/generated/")]
pub struct PreferencesResponse {
    pub group_id: String,
    pub timezone: String,
    pub planning_weeks: u8,
    pub plan_start_date: String,
    pub current_week_index: u8,
    pub plan_expired: bool,
    pub weeks: Vec<WeekPreferencesDto>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateWeekRequest {
    pub week_index: u8,
    pub intervals: Vec<IntervalDto>,
}

#[derive(Debug, Deserialize)]
pub struct UpdatePreferencesRequest {
    pub weeks: Vec<UpdateWeekRequest>,
}

pub async fn get_preferences(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(group_id): Path<i64>,
) -> Result<Json<PreferencesResponse>, ApiError> {
    let group = group_id_from_path(group_id)?;
    let timezone = auth.require_timezone()?;

    let prefs = preferences::get_own(&state.db, auth.0.id, group)
        .await
        .map_err(map_preferences_error)?;

    Ok(Json(response_from_member(
        prefs,
        timezone,
        state.clock.now(),
    )?))
}

/// Replaces one or more planned weeks atomically.
pub async fn update_preferences(
    State(state): State<AppState>,
    auth: AuthenticatedUser,
    Path(group_id): Path<i64>,
    Json(body): Json<UpdatePreferencesRequest>,
) -> Result<Json<PreferencesResponse>, ApiError> {
    let group = group_id_from_path(group_id)?;
    let timezone = auth.require_timezone()?;

    if body.weeks.len() > MAX_WEEKS {
        return Err(ApiError::validation("too many weeks"));
    }
    let mut updates = Vec::with_capacity(body.weeks.len());
    for week in body.weeks {
        if week.intervals.len() > MAX_INTERVALS_PER_WEEK {
            return Err(ApiError::validation("too many intervals"));
        }
        updates.push(WeekUpdate {
            week_index: week.week_index,
            intervals: week
                .intervals
                .into_iter()
                .map(interval_from_dto)
                .collect::<Result<Vec<_>, _>>()?,
        });
    }

    let summary = groups::get_for_user(&state.db, auth.0.id, group)
        .await
        .map_err(map_group_error)?;

    let saved = preferences::replace(&state.db, auth.0.id, group, updates)
        .await
        .map_err(map_preferences_error)?;

    if saved.changed
        && !summary.is_owner()
        && let Some(bot) = &state.bot
    {
        notifications::preferences_changed(
            bot,
            &state.db,
            group,
            summary.name.as_str(),
            &texts::display_name(&auth.0),
        )
        .await;
    }

    Ok(Json(response_from_saved(
        saved,
        timezone,
        state.clock.now(),
    )?))
}

fn response_from_member(
    prefs: MemberPreferences,
    timezone: IanaTimezone,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PreferencesResponse, ApiError> {
    build_response(
        prefs.group_id,
        prefs.planning_weeks,
        prefs.plan_start_date,
        prefs.weeks,
        timezone,
        now,
    )
}

fn response_from_saved(
    saved: SavedPreferences,
    timezone: IanaTimezone,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PreferencesResponse, ApiError> {
    build_response(
        saved.group_id,
        saved.planning_weeks,
        saved.plan_start_date,
        saved.weeks,
        timezone,
        now,
    )
}

fn build_response(
    group_id: GroupId,
    planning_weeks: PlanningWeeks,
    plan_start_date: NaiveDate,
    weeks: Vec<WeekPreferences>,
    timezone: IanaTimezone,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<PreferencesResponse, ApiError> {
    let current_week_index =
        timezone::current_week_index(plan_start_date, planning_weeks.get(), now, timezone);
    let plan_end_date =
        timezone::plan_end_date(plan_start_date, planning_weeks.get()).map_err(map_time_error)?;
    let today = now.with_timezone(&timezone.as_tz()).date_naive();
    let plan_expired = today > plan_end_date;

    Ok(PreferencesResponse {
        group_id: group_id.get().to_string(),
        timezone: timezone.name().to_owned(),
        planning_weeks: planning_weeks.get(),
        plan_start_date: plan_start_date.format("%Y-%m-%d").to_string(),
        current_week_index,
        plan_expired,
        weeks: weeks
            .into_iter()
            .map(|week| {
                let week_start = timezone::planned_week_start(plan_start_date, week.week_index)
                    .map_err(map_time_error)?;
                let reference =
                    timezone::reference_week_from(timezone, week_start).map_err(map_time_error)?;
                Ok(WeekPreferencesDto {
                    week_index: week.week_index,
                    start_date: reference.start_date.format("%Y-%m-%d").to_string(),
                    end_date: reference.end_date.format("%Y-%m-%d").to_string(),
                    setup_completed: week.setup_completed_at.is_some(),
                    intervals: week.intervals.into_iter().map(interval_dto).collect(),
                })
            })
            .collect::<Result<Vec<_>, ApiError>>()?,
    })
}

fn group_id_from_path(raw: i64) -> Result<GroupId, ApiError> {
    GroupId::new(raw).map_err(|_| ApiError::validation("invalid group id"))
}

fn interval_dto(interval: PreferenceInterval) -> IntervalDto {
    IntervalDto {
        weekday: interval.weekday().number(),
        start_minute: interval.start_minute(),
        end_minute: interval.end_minute(),
    }
}

fn interval_from_dto(dto: IntervalDto) -> Result<PreferenceInterval, ApiError> {
    let weekday =
        Weekday::from_number(dto.weekday).map_err(|_| ApiError::validation("invalid weekday"))?;
    PreferenceInterval::new(weekday, dto.start_minute, dto.end_minute)
        .map_err(|_| ApiError::validation("invalid preference interval"))
}

fn map_preferences_error(error: PreferencesError) -> ApiError {
    match error {
        PreferencesError::NotAMember(_) => ApiError::not_a_member(),
        PreferencesError::WeekOutOfRange { .. } | PreferencesError::DuplicateWeek(_) => {
            ApiError::validation("invalid planned week")
        }
        PreferencesError::Validation(_) => ApiError::validation("invalid preference intervals"),
        PreferencesError::CorruptData(_) | PreferencesError::Database(_) => {
            tracing::error!("preferences storage error");
            ApiError::internal()
        }
    }
}

fn map_time_error(error: TimeError) -> ApiError {
    tracing::error!(error = %error, "preferences week calculation failed");
    ApiError::internal()
}

fn map_group_error(error: GroupError) -> ApiError {
    match error {
        GroupError::NotAMember(_) => ApiError::not_a_member(),
        GroupError::GroupNotFound(_) => ApiError::group_not_found(),
        _ => {
            tracing::error!("group lookup failed");
            ApiError::internal()
        }
    }
}
