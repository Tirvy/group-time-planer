-- 0003_plan_anchor.sql
--
-- Planned weeks need an absolute anchor. Without it, week 0 would silently
-- slide to a new date every time "now" changed and previously saved weeks would
-- appear to move. The anchor is the Monday of the week in which the group was
-- created (UTC backfill) or the owner's current week when re-planning.
--
-- The default is a Monday so existing rows satisfy the CHECK before the
-- backfill runs. New inserts always provide an explicit value.

ALTER TABLE groups
    ADD COLUMN plan_start_date TEXT NOT NULL DEFAULT '2026-01-05'
        CHECK (strftime('%w', plan_start_date) = '1');

UPDATE groups
SET plan_start_date = date(
    created_at / 1000,
    'unixepoch',
    'weekday 0',
    '-6 days'
);
