/// Maximum group size, including the owner.
pub const MAX_GROUP_MEMBERS: usize = 20;

/// Maximum group name length in Unicode characters (not bytes).
pub const MAX_GROUP_NAME_CHARS: usize = 64;

/// Groups plan at least the upcoming week and at most four weeks ahead.
pub const MIN_PLANNING_WEEKS: u8 = 1;
pub const MAX_PLANNING_WEEKS: u8 = 4;
pub const DEFAULT_PLANNING_WEEKS: u8 = 1;

/// Number of consecutive Monday–Sunday weeks a group plans.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PlanningWeeks(u8);

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("planning weeks must be between {MIN_PLANNING_WEEKS} and {MAX_PLANNING_WEEKS}")]
pub struct PlanningWeeksError;

impl PlanningWeeks {
    pub fn new(value: u8) -> Result<Self, PlanningWeeksError> {
        if (MIN_PLANNING_WEEKS..=MAX_PLANNING_WEEKS).contains(&value) {
            Ok(Self(value))
        } else {
            Err(PlanningWeeksError)
        }
    }

    pub fn get(self) -> u8 {
        self.0
    }

    /// Zero-based week indices that belong to this plan.
    pub fn indices(self) -> impl Iterator<Item = u8> {
        0..self.0
    }

    pub fn contains(self, week_index: u8) -> bool {
        week_index < self.0
    }
}

impl Default for PlanningWeeks {
    fn default() -> Self {
        Self(DEFAULT_PLANNING_WEEKS)
    }
}

#[cfg(test)]
mod planning_weeks_tests {
    use super::*;

    #[test]
    fn accepts_one_to_four_weeks() {
        for value in MIN_PLANNING_WEEKS..=MAX_PLANNING_WEEKS {
            assert_eq!(PlanningWeeks::new(value).unwrap().get(), value);
        }
        assert!(PlanningWeeks::new(0).is_err());
        assert!(PlanningWeeks::new(5).is_err());
    }

    #[test]
    fn contains_only_planned_zero_based_indices() {
        let plan = PlanningWeeks::new(3).unwrap();
        assert_eq!(plan.indices().collect::<Vec<_>>(), vec![0, 1, 2]);
        assert!(plan.contains(2));
        assert!(!plan.contains(3));
    }
}

/// Trimmed, validated group display name.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GroupNameError {
    #[error("group name must not be empty")]
    Empty,
    #[error("group name must be at most {max} characters, got {actual}")]
    TooLong { max: usize, actual: usize },
    #[error("group name must not contain control characters")]
    ControlCharacter,
}

impl GroupName {
    /// Trims the input, then enforces a 1..=64 character length and rejects
    /// control characters that would break bot messages or the UI.
    pub fn parse(raw: &str) -> Result<Self, GroupNameError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(GroupNameError::Empty);
        }
        if trimmed.chars().any(char::is_control) {
            return Err(GroupNameError::ControlCharacter);
        }
        let actual = trimmed.chars().count();
        if actual > MAX_GROUP_NAME_CHARS {
            return Err(GroupNameError::TooLong {
                max: MAX_GROUP_NAME_CHARS,
                actual,
            });
        }
        Ok(Self(trimmed.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for GroupName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_and_accepts_unicode_names() {
        let name = GroupName::parse("  Мифик+ по средам  ").unwrap();
        assert_eq!(name.as_str(), "Мифик+ по средам");
    }

    #[test]
    fn rejects_empty_or_whitespace_only_names() {
        assert_eq!(GroupName::parse(""), Err(GroupNameError::Empty));
        assert_eq!(GroupName::parse("   \t\n "), Err(GroupNameError::Empty));
    }

    #[test]
    fn counts_characters_not_bytes() {
        let exactly_64 = "я".repeat(MAX_GROUP_NAME_CHARS);
        assert!(GroupName::parse(&exactly_64).is_ok());

        let too_long = "я".repeat(MAX_GROUP_NAME_CHARS + 1);
        assert_eq!(
            GroupName::parse(&too_long),
            Err(GroupNameError::TooLong {
                max: MAX_GROUP_NAME_CHARS,
                actual: MAX_GROUP_NAME_CHARS + 1,
            })
        );
    }

    #[test]
    fn rejects_control_characters() {
        assert_eq!(
            GroupName::parse("Рейд\nвторая строка"),
            Err(GroupNameError::ControlCharacter)
        );
    }
}
