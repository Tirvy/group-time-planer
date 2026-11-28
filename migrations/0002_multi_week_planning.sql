-- 0002_multi_week_planning.sql
--
-- Groups plan one to four consecutive Monday–Sunday weeks. Each week stores its
-- own recurring weekday/time intervals, and each member completes setup per
-- week. Existing preferences belong to the first planned week (index 0).
--
-- Invariants added here:
--   * planning_weeks is 1..=4.
--   * week_index is 0..3 and must be below the group's planning_weeks
--     (enforced by service code; SQLite cannot express the cross-table check).
--   * Overlap is scoped to one group, member, week and weekday.
--   * Per-week setup is recorded only for existing memberships and cascades
--     with the membership.

ALTER TABLE groups
    ADD COLUMN planning_weeks INTEGER NOT NULL DEFAULT 1
        CHECK (planning_weeks BETWEEN 1 AND 4);

ALTER TABLE weekly_preferences
    ADD COLUMN week_index INTEGER NOT NULL DEFAULT 0
        CHECK (week_index BETWEEN 0 AND 3);

-- Recreate the overlap triggers so the same weekday in different weeks is
-- allowed while overlaps within one week remain rejected.
DROP TRIGGER trg_weekly_preferences_no_overlap_insert;
DROP TRIGGER trg_weekly_preferences_no_overlap_update;

CREATE TRIGGER trg_weekly_preferences_no_overlap_insert
BEFORE INSERT ON weekly_preferences
FOR EACH ROW
WHEN EXISTS (
    SELECT 1
    FROM weekly_preferences p
    WHERE p.group_id = NEW.group_id
      AND p.user_id = NEW.user_id
      AND p.week_index = NEW.week_index
      AND p.weekday = NEW.weekday
      AND NEW.start_minute < p.end_minute
      AND p.start_minute < NEW.end_minute
)
BEGIN
    SELECT RAISE(ABORT, 'overlapping_intervals');
END;

CREATE TRIGGER trg_weekly_preferences_no_overlap_update
BEFORE UPDATE OF group_id, user_id, week_index, weekday, start_minute, end_minute
ON weekly_preferences
FOR EACH ROW
WHEN EXISTS (
    SELECT 1
    FROM weekly_preferences p
    WHERE p.id <> OLD.id
      AND p.group_id = NEW.group_id
      AND p.user_id = NEW.user_id
      AND p.week_index = NEW.week_index
      AND p.weekday = NEW.weekday
      AND NEW.start_minute < p.end_minute
      AND p.start_minute < NEW.end_minute
)
BEGIN
    SELECT RAISE(ABORT, 'overlapping_intervals');
END;

DROP INDEX idx_weekly_preferences_member;
CREATE INDEX idx_weekly_preferences_member
    ON weekly_preferences (group_id, user_id, week_index, weekday, start_minute);

CREATE TABLE member_week_setup (
    group_id            INTEGER NOT NULL,
    user_id             INTEGER NOT NULL,
    week_index          INTEGER NOT NULL CHECK (week_index BETWEEN 0 AND 3),
    setup_completed_at  INTEGER NOT NULL,
    PRIMARY KEY (group_id, user_id, week_index),
    FOREIGN KEY (group_id, user_id)
        REFERENCES group_members (group_id, user_id) ON DELETE CASCADE
);

-- Existing members had one completed calendar; it becomes the first week.
INSERT INTO member_week_setup (group_id, user_id, week_index, setup_completed_at)
SELECT group_id, user_id, 0, setup_completed_at
FROM group_members
WHERE setup_completed_at IS NOT NULL;
