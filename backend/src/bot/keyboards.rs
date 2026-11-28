use teloxide::types::{InlineKeyboardButton, InlineKeyboardMarkup, WebAppInfo};
use url::Url;

use crate::{
    domain::{GroupId, InvitationId, InvitationToken, UserId},
    services::{groups::GroupSummary, members::MemberSummary},
};

use super::{callbacks, texts};

pub fn main_menu() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "Создать группу",
            callbacks::MENU_CREATE,
        )],
        vec![InlineKeyboardButton::callback(
            "Мои группы",
            callbacks::MENU_GROUPS,
        )],
        vec![InlineKeyboardButton::callback(
            "Открыть календарь",
            callbacks::MENU_CALENDAR,
        )],
        vec![InlineKeyboardButton::callback(
            "Расписание картинкой",
            callbacks::MENU_TIMETABLE,
        )],
        vec![InlineKeyboardButton::callback(
            "Помощь",
            callbacks::MENU_HELP,
        )],
    ])
}

/// The single next step after a user creates or joins a group.
pub fn calendar_cta(url: Url) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![InlineKeyboardButton::web_app(
        "Настроить календарь",
        WebAppInfo { url },
    )]])
}

/// Planning horizon choice shown after the group name is received.
pub fn planning_weeks_picker() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "1 неделя",
            callbacks::create_weeks(1),
        )],
        vec![InlineKeyboardButton::callback(
            "2 недели",
            callbacks::create_weeks(2),
        )],
        vec![InlineKeyboardButton::callback(
            "3 недели",
            callbacks::create_weeks(3),
        )],
        vec![InlineKeyboardButton::callback(
            "4 недели",
            callbacks::create_weeks(4),
        )],
    ])
}

/// Owner-only period change choices.
pub fn period_options(group: GroupId, current_weeks: u8) -> InlineKeyboardMarkup {
    let rows: Vec<Vec<InlineKeyboardButton>> = (1..=4)
        .map(|weeks| {
            let label = if weeks == current_weeks {
                format!("{} · текущий", texts::weeks_label(weeks))
            } else {
                texts::weeks_label(weeks)
            };
            vec![InlineKeyboardButton::callback(
                label,
                callbacks::change_period(group, weeks),
            )]
        })
        .collect();
    InlineKeyboardMarkup::new(rows)
}

/// Recovery actions for an invalid, expired or revoked invitation.
pub fn invitation_recovery() -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "Мои группы",
            callbacks::MENU_GROUPS,
        )],
        vec![InlineKeyboardButton::callback(
            "Помощь",
            callbacks::MENU_HELP,
        )],
    ])
}

pub fn groups_menu(groups: &[GroupSummary]) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = groups
        .iter()
        .map(|group| {
            vec![InlineKeyboardButton::callback(
                group_label(group),
                callbacks::select_group(group.id),
            )]
        })
        .collect();

    rows.push(vec![InlineKeyboardButton::callback(
        "Создать группу",
        callbacks::MENU_CREATE,
    )]);
    rows.push(vec![InlineKeyboardButton::callback(
        "Помощь",
        callbacks::MENU_HELP,
    )]);

    InlineKeyboardMarkup::new(rows)
}

fn group_label(group: &GroupSummary) -> String {
    format!(
        "{} · {}",
        texts::truncate(group.name.as_str(), 42),
        group.member_count
    )
}

pub fn invitation_preview_actions(
    token: &InvitationToken,
    can_join: bool,
    is_member: bool,
) -> InlineKeyboardMarkup {
    let mut rows = Vec::new();

    if can_join {
        rows.push(vec![InlineKeyboardButton::callback(
            "Вступить в группу",
            callbacks::join_invitation(token),
        )]);
    }

    rows.push(vec![InlineKeyboardButton::callback(
        if is_member {
            "Мои группы"
        } else {
            "В меню"
        },
        if is_member {
            callbacks::MENU_GROUPS
        } else {
            callbacks::MENU_HELP
        },
    )]);

    InlineKeyboardMarkup::new(rows)
}

pub fn invitation_actions(invitation: InvitationId) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![vec![InlineKeyboardButton::callback(
        "Отозвать приглашение",
        callbacks::revoke_invitation(invitation),
    )]])
}

pub fn leave_confirmation(group: GroupId) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "Покинуть группу",
            callbacks::confirm_leave(group),
        )],
        vec![InlineKeyboardButton::callback("Отмена", callbacks::CANCEL)],
    ])
}

pub fn transfer_selection(group: GroupId, members: &[MemberSummary]) -> InlineKeyboardMarkup {
    let mut rows: Vec<Vec<InlineKeyboardButton>> = members
        .iter()
        .map(|member| {
            vec![InlineKeyboardButton::callback(
                texts::truncate(&texts::member_name(member), 48),
                callbacks::select_transfer(group, member.user_id),
            )]
        })
        .collect();

    rows.push(vec![InlineKeyboardButton::callback(
        "Отмена",
        callbacks::CANCEL,
    )]);

    InlineKeyboardMarkup::new(rows)
}

pub fn transfer_confirmation(group: GroupId, target: UserId) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "Передать владение",
            callbacks::confirm_transfer(group, target),
        )],
        vec![InlineKeyboardButton::callback("Отмена", callbacks::CANCEL)],
    ])
}

pub fn delete_confirmation(group: GroupId) -> InlineKeyboardMarkup {
    InlineKeyboardMarkup::new(vec![
        vec![InlineKeyboardButton::callback(
            "Удалить группу",
            callbacks::confirm_delete(group),
        )],
        vec![InlineKeyboardButton::callback("Отмена", callbacks::CANCEL)],
    ])
}

#[cfg(test)]
mod tests {
    use teloxide::types::InlineKeyboardButtonKind;

    use super::*;
    use crate::domain::{GroupName, MemberRole};

    fn callback_data(markup: &InlineKeyboardMarkup) -> Vec<String> {
        markup
            .inline_keyboard
            .iter()
            .flatten()
            .map(|button| match &button.kind {
                InlineKeyboardButtonKind::CallbackData(data) => data.clone(),
                other => panic!("unexpected button kind: {other:?}"),
            })
            .collect()
    }

    #[test]
    fn main_menu_contains_expected_actions() {
        let data = callback_data(&main_menu());
        assert_eq!(
            data,
            vec![
                callbacks::MENU_CREATE.to_owned(),
                callbacks::MENU_GROUPS.to_owned(),
                callbacks::MENU_CALENDAR.to_owned(),
                callbacks::MENU_TIMETABLE.to_owned(),
                callbacks::MENU_HELP.to_owned()
            ]
        );
    }

    #[test]
    fn calendar_cta_opens_the_group_web_app() {
        let url = Url::parse("https://example.com/?group=7").unwrap();
        let markup = calendar_cta(url.clone());

        assert_eq!(markup.inline_keyboard.len(), 1);
        assert_eq!(markup.inline_keyboard[0][0].text, "Настроить календарь");
        match &markup.inline_keyboard[0][0].kind {
            InlineKeyboardButtonKind::WebApp(actual) => assert_eq!(&actual.url, &url),
            other => panic!("unexpected button kind: {other:?}"),
        }
    }

    #[test]
    fn planning_weeks_picker_offers_one_to_four_weeks() {
        let data = callback_data(&planning_weeks_picker());
        assert_eq!(
            data,
            vec![
                callbacks::create_weeks(1),
                callbacks::create_weeks(2),
                callbacks::create_weeks(3),
                callbacks::create_weeks(4),
            ]
        );
    }

    #[test]
    fn period_options_mark_the_current_horizon() {
        let group = crate::domain::GroupId::new(7).unwrap();
        let markup = period_options(group, 2);
        let data = callback_data(&markup);

        assert_eq!(
            data,
            vec![
                callbacks::change_period(group, 1),
                callbacks::change_period(group, 2),
                callbacks::change_period(group, 3),
                callbacks::change_period(group, 4),
            ]
        );
        assert_eq!(markup.inline_keyboard[1][0].text, "2 недели · текущий");
    }

    #[test]
    fn invitation_recovery_offers_groups_and_help() {
        let data = callback_data(&invitation_recovery());
        assert_eq!(
            data,
            vec![
                callbacks::MENU_GROUPS.to_owned(),
                callbacks::MENU_HELP.to_owned()
            ]
        );
    }

    #[test]
    fn groups_menu_lists_each_group_then_actions() {
        let groups = vec![GroupSummary {
            id: crate::domain::GroupId::new(7).unwrap(),
            name: GroupName::parse("Рейд").unwrap(),
            role: MemberRole::Owner,
            color: "#4DD0E1".to_owned(),
            member_count: 3,
            planning_weeks: crate::domain::PlanningWeeks::new(1).unwrap(),
            plan_start_date: chrono::NaiveDate::from_ymd_opt(2026, 11, 16).unwrap(),
            setup_completed_at: None,
        }];

        let markup = groups_menu(&groups);
        let data = callback_data(&markup);

        assert_eq!(data.len(), 3);
        assert_eq!(data[0], "group:7");
        assert_eq!(data[1], callbacks::MENU_CREATE);
        assert_eq!(data[2], callbacks::MENU_HELP);
        assert_eq!(markup.inline_keyboard[0][0].text, "Рейд · 3");
    }
}
