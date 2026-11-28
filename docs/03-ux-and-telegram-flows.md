# 03. UX and Telegram Flows

## 1. Main bot menu
All user-facing text is Russian. Suggested main actions:
- «Мои группы»
- «Создать группу»
- «Открыть календарь»
- «Расписание картинкой» — отправляет PNG-расписание активной группы
- «Помощь»

Use Telegram commands as shortcuts, not as the only discoverable navigation.

## 2. Commands
| Command | Behavior |
|---|---|
| `/create` | Guided group creation |
| `/groups` | List/select groups |
| `/invite` | Create or show invitation for selected group |
| `/calendar` | Open Mini App calendar for selected group |
| `/period` | Owner-only: start a new 1–4 week planning period from the current week |
| `/timetable` | Generate and send PNG timetable |
| `/besttime` | Show ranked preference intervals |
| `/members` | Show group members and setup status |
| `/leave` | Leave group, with confirmation; owner must transfer/delete first |
| `/transfer` | Transfer ownership to an existing member |
| `/delete` | Delete group, owner only, with confirmation |
| `/help` | Explain the product and commands |

If a command requires a group and the user belongs to multiple groups, show a group picker. If there is exactly one group, it may be selected automatically. If there are no groups, show create/join guidance.

After the group name, `/create` asks «На сколько недель вперёд планируем?» with buttons for 1, 2, 3 or 4 weeks. The group is created only after that choice, then the bot returns the invitation link and a «Настроить календарь» Web App action, so setup is one tap away instead of another menu step.

## 3. Invitation preview
Deep link: `https://t.me/<BOT_USERNAME>?start=join_<TOKEN>`.
1. Parse start payload and locate token hash.
2. Validate that invitation exists, is active, not expired, group exists and group has capacity.
3. Show group name, owner, member count, member names and «Вступить в группу» button.
4. Do not create membership at preview time.
5. On confirmation, revalidate everything inside the membership transaction.
6. On success, show «Вы вступили в группу» and a «Настроить календарь» action.
7. Notify current owner best-effort.
8. For an invalid, expired or revoked link, explain that the owner must send a new link and offer «Мои группы» and «Помощь» actions.

## 4. First calendar opening / timezone selection
1. Authenticate Mini App request using Telegram `initData`.
2. If the user's timezone is absent, block calendar view and show timezone selection.
3. Suggest browser-detected IANA timezone where available, but require explicit confirmation.
4. Save timezone to user profile.
5. Continue to calendar, defaulting to the planned week that contains today in that timezone.

Timezone selector should support search by city/region and show the actual IANA identifier or a clear city/region label. Do not store a fixed UTC offset.

The entry point for changing the timezone later intentionally stays at the bottom of the Mini App, below the planner. Travel is infrequent, so it must not take prominent navigation space; the change still requires the explanation and confirmation below.

## 5. Calendar editor
- Week columns/days: Monday through Sunday.
- Vertical time axis: 00:00 through 24:00.
- Cell size: 30 minutes.
- When the group plans more than one week, show explicit week buttons (Неделя 1 … Неделя N) and the selected week's date range. The selected week also drives the combined and best-time views.
- On first open, select the planned week containing today. Past weeks remain selectable, but the app never defaults to them. If the whole period has passed, select the last week and show a period-ended notice.
- Each planned week has its own draft and saved state. Switching weeks must not discard unsaved changes in other weeks.
- Selected cells use the member's stable group color (or a strong selected treatment in own editor).
- Tap/click toggles one cell.
- Pointer drag paints or erases a continuous interval based on the initial cell state.
- Undo and redo (buttons plus Ctrl/Cmd+Z and Ctrl/Cmd+Shift+Z) work over temporary drafts. One pointer gesture is one undo step. The old «Очистить» action is replaced by undo.
- Save and reset-to-saved actions are explicit. Save submits changed weeks and a pending week the member is currently viewing.
- Save controls are available immediately for a pending member, including saving an empty calendar.
- For a pending week with an empty grid, offer 2–3 one-tap presets (weekday evenings, weekend afternoons, every evening) that prefill the grid for review. Presets never save automatically.
- «Скопировать неделю» copies the current draft week to every other planned week after a confirmation that explains the overwrite. The copy itself is one undo step.
- Warn on unsaved navigation.
- Mobile: preserve vertical scrolling; do not require drag for basic editing.

## 6. Viewing individual calendars
From the member list or timetable, select a member to open their individual calendar. All members can view all individual calendars. Display member name, stable color, setup status, and reference week. Read-only for other members.

## 7. Combined timetable
Show all members' availability using their stable colors for the selected planned week. Include a legend, per-week pending setup state and the selected week's date range. Display times in the viewer's selected timezone. The view must make it clear that a blank cell means "unavailable", not "unknown".

## 8. Best-time output
Display ranked intervals for the selected planned week with count, for example:
- «Понедельник, 19:00–20:30 · доступны 5 участников».
Use wording equivalent to “available”, never imply a live presence check. Explain that unconfigured members are excluded.

## 9. Ownership transfer
1. Owner invokes `/transfer`.
2. Show existing members except current owner.
3. Owner selects target and confirms.
4. Backend revalidates owner and target membership in a transaction.
5. Update owner; old owner remains member.
6. Notify new owner best-effort.

## 9a. Changing the planning period
1. Owner runs `/period`; if several groups exist, the usual group picker applies.
2. Bot shows the current horizon and buttons for 1–4 weeks.
3. The new period starts from the current week in the owner's timezone. The owner must have a timezone configured.
4. Weeks whose dates overlap the old plan keep their intervals and per-week setup.
5. New dates outside the old plan receive each member's latest saved pattern as intervals without setup completion; members must review and save them.
6. Overall setup is recomputed: members missing any new week return to pending.
7. Post the new period and a «Настроить календарь» Web App action. Only the owner may change the period.

## 10. Leave and delete
- Regular member: `/leave`, show group name and confirmation; on confirm remove membership and scoped preferences; notify owner.
- Owner: cannot leave while owner. Offer transfer ownership or delete group.
- Delete: owner-only confirmation that clearly states all group data will be deleted. Capture member Telegram IDs before cascade deletion, then best-effort notify them.

## 11. Visual design
Use Vuetify components and a consistent design system. Avoid generic unstyled scaffolding. Prioritize a polished compact mobile-first Mini App. Use accessible contrast, clear selected/unselected states, touch targets, loading/error/empty states and Russian copy. Do not overload the weekly grid with decorative elements.
