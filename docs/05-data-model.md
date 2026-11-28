# 05. Data Model (SQLite)

This is a logical schema proposal. The implementation agent may refine names/types, but must preserve the invariants.

## 1. `users`
- `id`: internal integer primary key.
- `telegram_id`: unique Telegram numeric identifier. Store safely as SQLite INTEGER (signed 64-bit) if validated to fit; expose as string in JSON/JavaScript to avoid precision loss.
- `username`: nullable, mutable.
- `first_name`: nullable/current display name.
- `last_name`: nullable/current display name.
- `timezone`: nullable IANA identifier until selected.
- `created_at`, `updated_at`.

Do not use username or display name as identity keys.

## 2. `groups`
- `id`: primary key (UUID/text or integer; choose one consistently).
- `name`: non-empty trimmed name.
- `owner_user_id`: FK to users.
- `planning_weeks`: integer `1..=4`, chosen when the group is created and changeable by the owner.
- `plan_start_date`: ISO date of the Monday that anchors planned week 0. Past weeks keep their dates instead of sliding.
- `created_at`, `updated_at`.
- Enforce owner membership at service/transaction level. SQLite cannot express every cross-table invariant as a simple FK; add tests and transactional checks.

## 3. `group_members`
- `group_id`: FK groups with `ON DELETE CASCADE`.
- `user_id`: FK users with `ON DELETE CASCADE`.
- `role`: `owner` or `member` (owner role should correspond to groups.owner_user_id).
- `color`: stable color value assigned within group.
- `setup_completed_at`: nullable overall aggregate; NULL means at least one planned week is pending, non-NULL means every planned week has been saved (even if zero preferences). Per-week state lives in `member_week_setup`.
- `joined_at`.
- Composite primary key / unique constraint `(group_id, user_id)`.
- Enforce maximum 20 members transactionally. Count and insert under a write transaction; handle SQLite busy/constraint outcomes.

## 4. `weekly_preferences`
- `id`: primary key.
- `group_id`, `user_id`: composite membership reference where practical; ensure preferences cannot exist for a non-member.
- `week_index`: zero-based planned week, `0..=3`, below `groups.planning_weeks`.
- `weekday`: Monday=1 ... Sunday=7 within that planned week.
- `start_minute`: integer 0..1439, multiple of 30.
- `end_minute`: integer 1..1440, multiple of 30, greater than start.
- Unique/overlap validation: no overlapping intervals for same group/user/week/weekday. Adjacent intervals are allowed. The same weekday/time may exist in different planned weeks. SQLite CHECK constraints validate bounds and multiples; triggers enforce overlap.
- Index `(group_id, user_id, week_index, weekday, start_minute)`.

Preference save replaces the provided weeks for `(group_id,user_id)` inside one transaction. Empty input for a week is valid and completes that week. Compare normalized old/new intervals per week before writing to decide whether to notify the owner.

Owner re-planning re-anchors `plan_start_date` to the current Monday and updates `planning_weeks` atomically. For every new week, a week with the same absolute dates keeps intervals and per-week setup. New dates outside the old range receive each member's latest saved interval pattern without a setup row. All per-week rows are rewritten under the new indices; overall setup is recomputed.

## 4a. `member_week_setup`
- `group_id`, `user_id`, `week_index`: composite primary key and membership FK with cascade.
- `setup_completed_at`: first successful save for that planned week; never moved by later saves.
- `group_members.setup_completed_at` remains the overall aggregate and is set only when every planned week has a row here. Re-planning recomputes it: adding unsaved weeks can clear it back to pending. For one-week groups this is equivalent to the old behavior.

## 5. `invitations`
- `id`: primary key.
- `group_id`: FK groups with cascade.
- `token_hash`: unique; never store raw token.
- `created_by_user_id`: FK users.
- `created_at`, nullable `expires_at`, nullable `revoked_at`.
- Optional label/metadata only if needed; avoid overbuilding.

## 6. `notification_log` (optional)
Can be omitted initially if structured application logs are sufficient. If implemented, store event type, recipient, status, error category and timestamp. Never store bot token or raw auth/invitation secrets. Notification failures must not affect domain transactions.

## 7. Referential integrity
- Enable `PRAGMA foreign_keys=ON` on every connection.
- Group deletion cascades membership, preferences, per-week setup and invitations.
- Membership deletion cascades only that member's preferences and per-week setup for that group.
- User profile remains if they leave a group.
- Leaving group A must not affect group B preferences.

## 8. Constraints and transaction rules
- Unique `(group_id,user_id)` membership.
- Maximum 20 members per group.
- One owner per group, reflected consistently in `groups.owner_user_id` and membership role.
- Invitation join: validate + count + insert atomically.
- Ownership transfer: validate owner and target membership + update owner and roles atomically.
- Preference save: validate planned week indices and normalized intervals + replace the submitted weeks + update per-week and overall setup state atomically.
- Group deletion: owner authorization and deletion transaction; capture recipients before deletion for best-effort notifications.

## 9. Git ignore
At minimum:
```gitignore
/data/
.env
*.db
*.db-wal
*.db-shm
```
Database path is project-local `data/app.db`. No automated backups in MVP.
