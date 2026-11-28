/**
 * Centralized Russian UI strings. Components must not hardcode user-facing text
 * so that future localization can replace this module wholesale.
 */
function participantsRu(count: number): string {
  const mod100 = count % 100
  const word =
    mod100 >= 11 && mod100 <= 14
      ? 'участников'
      : count % 10 === 1
        ? 'участник'
        : count % 10 >= 2 && count % 10 <= 4
          ? 'участника'
          : 'участников'
  return `${count} ${word}`
}

export const ru = {
  common: {
    cancel: 'Отмена',
    loading: 'Загрузка…',
    retry: 'Повторить',
    memberFallback: 'Участник',
    of: 'из',
  },
  auth: {
    checking: 'Проверяем данные Telegram…',
    noTelegramTitle: 'Откройте приложение через Telegram',
    noTelegramBody:
      'Авторизация выполняется только внутри Telegram Mini App. Внешний браузер не может подтвердить вашу личность.',
    errorTitle: 'Не удалось войти',
    expiredHint: 'Закройте и откройте Mini App заново.',
    retry: 'Повторить проверку',
  },
  timezone: {
    title: 'Выберите часовой пояс',
    body:
      'Он будет использоваться и для отметок в календаре, и для показа времени. ' +
      'Часовой пояс можно изменить позже.',
    requiredHint: 'Без выбранного часового пояса календарь недоступен.',
    changeTitle: 'Изменить часовой пояс',
    current: 'Текущий часовой пояс',
    changeWarning:
      'После изменения изменится и трактовка ваших отметок, и время, которое вы видите в календаре.',
    label: 'Часовой пояс',
    searchHint: 'Начните вводить город или регион, например Europe/Berlin.',
    noResults: 'Ничего не найдено',
    suggested: 'Определён часовой пояс устройства',
    useSuggested: 'Использовать',
    save: 'Сохранить часовой пояс',
    saving: 'Сохраняем…',
    confirmTitle: 'Изменить часовой пояс?',
    confirmBody:
      'Время в календаре и трактовка ваших отметок изменятся. Продолжить?',
    confirm: 'Изменить',
    saved: 'Часовой пояс сохранён',
  },
  home: {
    changeTimezone: 'Изменить часовой пояс',
  },
  planner: {
    dayShort: ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'],
    dayFull: [
      'Понедельник',
      'Вторник',
      'Среда',
      'Четверг',
      'Пятница',
      'Суббота',
      'Воскресенье',
    ],
    groupLabel: 'Группа',
    chooseGroup: 'Выберите группу, чтобы открыть календарь.',
    noGroupsTitle: 'У вас пока нет групп',
    noGroupsBody:
      'Создайте группу в боте командой /create, затем вернитесь в приложение.',
    loadingGroups: 'Загружаем группы…',
    loadingPreferences: 'Загружаем календарь…',
    loadingCalendar: 'Загружаем общий календарь…',
    loadingBest: 'Загружаем рейтинг…',
    calendarLoadError: 'Не удалось загрузить календарь группы.',
    tabMine: 'Мой',
    tabCombined: 'Общий',
    tabMembers: 'Участники',
    tabBest: 'Лучшее',
    combinedTitle: 'Общий вид',
    combinedSubtitle: 'Доступность всех участников в вашем часовом поясе.',
    referenceWeekLabel: 'Неделя',
    viewerTimezoneLabel: 'Часовой пояс',
    membersPrefer: 'Доступны в это время',
    nobodyMarked: 'Никто не доступен в это время.',
    close: 'Закрыть',
    combinedDirtyNote:
      'Показаны сохранённые отметки. Несохранённые изменения не включены.',
    memberCalendarTitle: 'Календарь участника',
    backToMembers: 'К списку участников',
    membersTitle: 'Участники',
    memberScheduleLoading: 'Загружаем календарь участника…',
    memberScheduleError: 'Не удалось загрузить календарь участника.',
    noSegments: 'Недоступно.',
    pendingNoCalendar: 'Календарь не настроен.',
    timezoneHint: 'Время показано в вашем часовом поясе.',
    bestTimeTitle: 'Лучшее время',
    bestTimeSubtitle: 'Рейтинг доступности за неделю.',
    bestConfigured: 'Настроили календарь',
    bestPending: 'Не настроили',
    bestEmpty: 'Пока нет отмеченного времени для рейтинга.',
    bestNoConfigured: 'Пока никто не настроил календарь.',
    bestLoadError: 'Не удалось загрузить рейтинг.',
    bestNote:
      'Это отмеченная участниками доступность. Пустая клетка означает недоступность. ' +
      'Участники без настроенного календаря исключены из рейтинга.',
    bestFilterAll: 'Все',
    bestFilterAtLeastTwo: 'От 2 участников',
    bestNoOverlap: 'Нет времени, когда доступны двое или больше.',
    bestShowAll: (count: number) => `Показать все (${count})`,
    bestShowLess: 'Свернуть',
    bestMembersTitle: 'Доступны в это время',
    memberTimezone: 'Пояс участника',
    preferredBy: (count: number) =>
      count === 1
        ? `доступен ${participantsRu(count)}`
        : `доступны: ${participantsRu(count)}`,
    retry: 'Повторить',
    owner: 'владелец',
    member: 'участник',
    calendarTitle: 'Ваш недельный календарь',
    calendarSubtitle: 'Отметьте получасовые интервалы, когда вы доступны.',
    pendingBanner:
      'Календарь ещё не настроен. Отметьте время, когда вы доступны, и сохраните. ' +
      'Пустой календарь тоже можно сохранить — это значит, что вы недоступны всю неделю.',
    calendarActions: 'Действия с календарём',
    presetsTitle: 'Быстрый старт',
    presetsHint: 'Выберите готовый вариант, затем поправьте его вручную.',
    presetWeekdayEvenings: 'Будни 19:00–22:00',
    presetWeekendAfternoons: 'Выходные 12:00–18:00',
    presetEveryEvening: 'Каждый день 20:00–23:00',
    emptyCompletedBanner:
      'Вы сохранили пустой календарь: вы недоступны всю неделю.',
    configuredBanner: 'Календарь настроен.',
    setupPendingShort: 'календарь не настроен',
    setupCompletedShort: 'календарь настроен',
    unsaved: 'Несохранённые изменения',
    save: 'Сохранить',
    saving: 'Сохраняем…',
    undo: 'Отменить',
    redo: 'Повторить',
    undoHint: 'Отменить (Ctrl+Z)',
    redoHint: 'Повторить (Ctrl+Shift+Z)',
    reset: 'Сбросить',
    weekLabel: (index: number) => `Неделя ${index + 1}`,
    weekOf: (index: number, total: number) =>
      `Неделя ${index + 1} из ${total}`,
    copyWeek: 'Скопировать неделю',
    copyWeekTitle: 'Скопировать неделю?',
    copyWeekBody: (from: number, total: number) =>
      `Отметки недели ${from} будут скопированы во все остальные недели (${total}). ` +
      'Текущие отметки в них будут заменены. Действие можно отменить кнопкой «Отменить».',
    copyWeekConfirm: 'Скопировать',
    copied: 'Неделя скопирована',
    weeksPlanned: (count: number) => `Недель в плане: ${count}`,
    planExpiredOwner:
      'Период планирования завершён. Задайте новый период командой /period в боте.',
    planExpiredMember:
      'Период планирования завершён. Владелец может задать новый период.',
    saved: 'Календарь сохранён',
    saveError: 'Не удалось сохранить календарь.',
    loadError: 'Не удалось загрузить календарь.',
    groupsLoadError: 'Не удалось загрузить группы.',
    legendSelected: 'Отмечено — вы доступны',
    legendBlank: 'Пустая клетка — недоступно',
    hint:
      'Нажмите на полчаса или проведите по сетке. Повторное нажатие снимает отметку. ' +
      'На телефоне вертикальная прокрутка страницы сохраняется.',
    discardTitle: 'Несохранённые изменения',
    discardBody:
      'Изменения в календаре будут потеряны при переходе к другой группе.',
    stay: 'Остаться',
    leave: 'Перейти без сохранения',
  },
  errors: {
    NETWORK_ERROR:
      'Не удалось связаться с сервером. Проверьте соединение и попробуйте снова.',
    HTTP_ERROR: 'Сервер вернул неожиданный ответ. Попробуйте позже.',
    AUTH_MISSING:
      'Не удалось подтвердить вход через Telegram. Откройте приложение заново.',
    AUTH_INVALID:
      'Данные Telegram недействительны. Закройте и откройте Mini App заново.',
    AUTH_EXPIRED:
      'Сессия Telegram устарела. Закройте и откройте Mini App заново.',
    AUTH_UNAVAILABLE:
      'Вход через Telegram временно недоступен. Попробуйте позже.',
    TIMEZONE_REQUIRED: 'Сначала выберите часовой пояс.',
    TIMEZONE_INVALID: 'Неизвестный часовой пояс. Выберите значение из списка.',
    NOT_A_MEMBER: 'Вы не являетесь участником этой группы.',
    GROUP_NOT_FOUND: 'Группа не найдена.',
    MEMBER_NOT_FOUND: 'Участник не найден в группе.',
    VALIDATION_ERROR: 'Проверьте введённые данные и попробуйте снова.',
    UNKNOWN: 'Произошла неизвестная ошибка. Попробуйте позже.',
  },
} as const
