# 06. Mini App API Contract

The exact route names may be refined during implementation, but behavior and authorization requirements are binding. All endpoints return JSON. Use consistent error envelopes and never trust user IDs from request bodies.

## 1. Authentication
Mini App sends Telegram `initData` to the backend, preferably via an `Authorization` header or dedicated exchange endpoint. Backend validates Telegram signature and freshness, resolves/creates the user, and issues a short-lived application session if desired. Every protected route derives user identity from validated server-side auth context.

## 2. Suggested endpoints

### `POST /api/auth/telegram`
Request: `{ "initData": "..." }`
Response: authenticated user summary, timezone state, and session token/cookie if implementing a session exchange.

### `GET /api/me`
Returns current user profile, timezone and timezone-setup status.

### `PUT /api/me/timezone`
Request: `{ "timezone": "Asia/Tbilisi" }`
Validate against IANA timezone database. Persist on user profile. The same timezone governs preference interpretation and timetable display.

### `GET /api/groups`
Returns groups for authenticated user, role, member count, planning horizon, own overall setup status and group metadata.

### `GET /api/groups/{group_id}`
Requires membership. Returns group summary and members, subject to product visibility rules.

### `GET /api/groups/{group_id}/calendar?week=N`
Requires membership and configured user timezone. `week` is a zero-based planned week and defaults to `0` for direct API use. Returns the selected Monday–Sunday reference week, viewer timezone, `week_index`, `planning_weeks`, `plan_start_date`, `current_week_index`, member summaries (including each member's IANA timezone), and converted interval/cell data for all members in that week. The Mini App selects `current_week_index` on open. Include each member's per-week setup status and stable color. Other members' calendars are read-only. A week outside the group's plan is `VALIDATION_ERROR`.

### `GET /api/groups/{group_id}/members/{user_id}/calendar?week=N`
Requires membership in group; target must be current member. Returns that member's preferences for the selected planned week converted into viewer timezone and their per-week setup state.

### `GET /api/groups/{group_id}/preferences`
Requires membership and configured timezone. Returns `planning_weeks`, `plan_start_date`, `current_week_index`, `plan_expired`, and every planned week with `week_index`, start/end dates, per-week `setup_completed` and intervals. `current_week_index` is the week containing today in the viewer's timezone; after the plan it clamps to the last week and `plan_expired` is true.

### `PUT /api/groups/{group_id}/preferences`
Requires membership and configured timezone. Request contains one or more weeks to replace:
```json
{ "weeks": [{ "week_index": 0, "intervals": [{"weekday":1,"start_minute":1080,"end_minute":1200}] }] }
```
Backend always saves for the authenticated user, never a user ID supplied by the client. Week indices must be unique and inside the group's planning horizon. Validate, normalize and replace the submitted weeks atomically; unsubmitted weeks are untouched. Empty intervals are valid and complete that week. The response has the same shape as `GET /preferences`.

### `GET /api/groups/{group_id}/best-time?week=N`
Requires membership and configured timezone. Returns ranked available intervals for the selected planned week, converted to viewer timezone. Include count, configured-member count, `current_week_index`, `plan_start_date` and the members available in each range; label as declared availability, not a live check.

### `GET /api/groups/{group_id}/timetable.png?week=N`
Requires membership and configured timezone. Returns PNG generated from the same timetable view model used by the interactive calendar for the selected planned week.

### `POST /api/groups/{group_id}/invitations`
Owner only. Creates invitation with random token, stores hash, returns deep link once. Do not return stored hash.

### `POST /api/invitations/{token}/preview`
Validates token and returns preview only; must not join.

### `POST /api/invitations/{token}/join`
Authenticated Telegram user only. Revalidate invitation, group existence, capacity and existing membership inside transaction. Idempotent for existing member.

### `DELETE /api/groups/{group_id}/invitations/{invitation_id}`
Owner only; revoke invitation.

### `POST /api/groups/{group_id}/transfer-ownership`
Owner only. Request target member ID. Transactionally verify target is existing member and transfer ownership. Former owner remains member.

### `POST /api/groups/{group_id}/leave`
Member only, except current owner. Remove membership and scoped preferences. Owner must transfer or delete.

### `DELETE /api/groups/{group_id}`
Owner only. Explicit confirmation at UI level; backend rechecks owner.

## 3. Response conventions
- Use stable machine-readable error codes, e.g. `AUTH_INVALID`, `TIMEZONE_REQUIRED`, `NOT_A_MEMBER`, `NOT_OWNER`, `GROUP_FULL`, `INVITATION_INVALID`, `INVITATION_EXPIRED`, `OWNER_CANNOT_LEAVE`, `VALIDATION_ERROR`.
- Include Russian-friendly message text or map error codes to centralized Russian frontend strings.
- Telegram IDs should be strings in JSON.
- Times in preference input are local weekday/minute values scoped to one planned week, not UTC timestamps.
- Converted calendar responses include explicit `week_index`, `planning_weeks`, reference week start/end and viewer timezone.

## 4. Authorization matrix
| Operation | Any authenticated user | Member | Owner |
|---|---:|---:|---:|
| List own groups | Yes | — | — |
| View group / members / calendars | No | Yes | Yes |
| Edit own preferences | No | Yes | Yes |
| Create invitation | No | No | Yes |
| Transfer ownership | No | No | Yes |
| Delete group | No | No | Yes |
| Leave group | No | Yes, unless owner | Owner must transfer first |

## 5. Period changes
Re-planning is owner-only and happens through the bot's `/period` command, not a Mini App API route. The backend re-anchors the plan to the current Monday, preserves availability by absolute date, copies the latest saved pattern into new dates as unsaved drafts, and recomputes overall setup atomically. `/besttime` and `/timetable` use the current planned week.

## 6. API design cautions
- Never accept `user_id` as authority for whose preferences are being edited.
- Check membership on every group-scoped route.
- Revalidate state inside transactions for race-prone actions.
- Avoid leaking group/member data to non-members through error messages.
- Apply request size limits and sensible rate limits, especially to invitation endpoints and image rendering.
