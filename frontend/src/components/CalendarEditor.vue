<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

import {
  mdiCheckCircleOutline,
  mdiCircleEditOutline,
  mdiContentCopy,
  mdiRedo,
  mdiUndo,
} from '@mdi/js'

import type { WeekPreferenceInput } from '../api/client'
import { ru } from '../i18n/ru'
import {
  intervalsToSlots,
  rangeSlots,
  sameSlots,
  slotsToIntervals,
} from '../planner/model'
import type { GroupDto, PreferencesResponse } from '../types/api'
import WeekGrid from './WeekGrid.vue'

const props = defineProps<{
  group: GroupDto
  preferences: PreferencesResponse
  weekIndex: number
  saving: boolean
  saveError: string | null
  /** False while another planner tab is visible; disables global shortcuts. */
  active?: boolean
}>()

const emit = defineEmits<{
  save: [weeks: WeekPreferenceInput[]]
  dirty: [value: boolean]
  selectWeek: [index: number]
}>()

interface HistoryEntry {
  board: number[][]
  weekIndex: number
}

function boardFrom(preferences: PreferencesResponse): number[][] {
  const board = Array.from(
    { length: preferences.planning_weeks },
    (): number[] => [],
  )
  for (const week of preferences.weeks) {
    if (week.week_index < board.length) {
      board[week.week_index] = intervalsToSlots(week.intervals)
    }
  }
  return board
}

function setupFrom(preferences: PreferencesResponse): boolean[] {
  const setup = Array.from(
    { length: preferences.planning_weeks },
    () => false,
  )
  for (const week of preferences.weeks) {
    if (week.week_index < setup.length) {
      setup[week.week_index] = week.setup_completed
    }
  }
  return setup
}

// Drafts and history cover every planned week. The grid shows one week at a
// time, while copy, save and undo work across the whole plan.
const drafts = ref<number[][]>(boardFrom(props.preferences))
const saved = ref<number[][]>(boardFrom(props.preferences))
const setup = ref<boolean[]>(setupFrom(props.preferences))

const undoStack = ref<HistoryEntry[]>([])
const redoStack = ref<HistoryEntry[]>([])
const copyOpen = ref(false)
const copiedSnackbar = ref(false)

let burstTimer: number | undefined
let burstOpen = false

const pending = computed(() => !setup.value[props.weekIndex])
const completedEmpty = computed(
  () => !pending.value && (saved.value[props.weekIndex]?.length ?? 0) === 0,
)
const dirty = computed(() =>
  drafts.value.some((slots, index) =>
    !sameSlots(slots, saved.value[index] ?? []),
  ),
)
const canSave = computed(
  () => (dirty.value || pending.value) && !props.saving,
)
const canUndo = computed(() => undoStack.value.length > 0 && !props.saving)
const canRedo = computed(() => redoStack.value.length > 0 && !props.saving)
const showActionBar = computed(
  () => dirty.value || pending.value || canUndo.value || canRedo.value,
)
const copySource = computed(() => props.weekIndex + 1)
const copyTargets = computed(() => props.preferences.planning_weeks - 1)
const showCopy = computed(() => props.preferences.planning_weeks > 1)

const activeSlots = computed({
  get: () => drafts.value[props.weekIndex] ?? [],
  set: (value: number[]) => {
    recordChange(true)
    drafts.value = drafts.value.map((slots, index) =>
      index === props.weekIndex ? [...value] : slots,
    )
  },
})

interface SlotPreset {
  key: string
  label: string
  slots: number[]
}

// First-run shortcuts. They only prefill the grid so the member can review and
// adjust the selection before saving; presets never save on their own.
const presets: SlotPreset[] = [
  {
    key: 'weekday-evenings',
    label: ru.planner.presetWeekdayEvenings,
    slots: rangeSlots([1, 2, 3, 4, 5], 19 * 60, 22 * 60),
  },
  {
    key: 'weekend-afternoons',
    label: ru.planner.presetWeekendAfternoons,
    slots: rangeSlots([6, 7], 12 * 60, 18 * 60),
  },
  {
    key: 'every-evening',
    label: ru.planner.presetEveryEvening,
    slots: rangeSlots([1, 2, 3, 4, 5, 6, 7], 20 * 60, 23 * 60),
  },
]

const showPresets = computed(
  () => pending.value && (drafts.value[props.weekIndex]?.length ?? 0) === 0,
)

watch(
  dirty,
  (value) => emit('dirty', value),
  { immediate: true },
)

watch(
  () => props.weekIndex,
  () => {
    // A gesture on a different week must be its own undo step.
    window.clearTimeout(burstTimer)
    burstOpen = false
  },
)

watch(
  () => props.preferences,
  (preferences) => {
    drafts.value = boardFrom(preferences)
    saved.value = boardFrom(preferences)
    setup.value = setupFrom(preferences)
    resetHistory()
  },
  { deep: true },
)

function cloneBoard(board: number[][]): number[][] {
  return board.map((slots) => [...slots])
}

/**
 * Snapshots the current drafts before a change. Grid interactions are
 * coalesced so one drag or tap burst becomes a single undo step; preset, copy
 * and reset are always discrete steps.
 */
function recordChange(coalesce: boolean): void {
  window.clearTimeout(burstTimer)
  if (!coalesce || !burstOpen) {
    undoStack.value.push({
      board: cloneBoard(drafts.value),
      weekIndex: props.weekIndex,
    })
    if (undoStack.value.length > 100) {
      undoStack.value.shift()
    }
  }
  redoStack.value = []
  burstOpen = coalesce
  if (coalesce) {
    burstTimer = window.setTimeout(() => {
      burstOpen = false
    }, 400)
  }
}

function resetHistory(): void {
  window.clearTimeout(burstTimer)
  burstOpen = false
  undoStack.value = []
  redoStack.value = []
}

function undo(): void {
  const previous = undoStack.value.pop()
  if (!previous) return
  window.clearTimeout(burstTimer)
  burstOpen = false
  redoStack.value.push({
    board: cloneBoard(drafts.value),
    weekIndex: props.weekIndex,
  })
  drafts.value = cloneBoard(previous.board)
  if (previous.weekIndex !== props.weekIndex) {
    emit('selectWeek', previous.weekIndex)
  }
}

function redo(): void {
  const next = redoStack.value.pop()
  if (!next) return
  window.clearTimeout(burstTimer)
  burstOpen = false
  undoStack.value.push({
    board: cloneBoard(drafts.value),
    weekIndex: props.weekIndex,
  })
  drafts.value = cloneBoard(next.board)
  if (next.weekIndex !== props.weekIndex) {
    emit('selectWeek', next.weekIndex)
  }
}

function applyPreset(preset: SlotPreset): void {
  if (props.saving) return
  recordChange(false)
  drafts.value = drafts.value.map((slots, index) =>
    index === props.weekIndex ? [...preset.slots] : slots,
  )
}

function resetToSaved(): void {
  if (!dirty.value) return
  recordChange(false)
  drafts.value = saved.value.map((slots) => [...slots])
}

function requestCopy(): void {
  if (!showCopy.value || props.saving) return
  copyOpen.value = true
}

function confirmCopy(): void {
  copyOpen.value = false
  recordChange(false)
  const source = [...(drafts.value[props.weekIndex] ?? [])]
  drafts.value = drafts.value.map(() => [...source])
  copiedSnackbar.value = true
}

function requestSave(): void {
  if (!canSave.value) return
  const weeks: WeekPreferenceInput[] = []

  for (let index = 0; index < drafts.value.length; index += 1) {
    const changed = !sameSlots(
      drafts.value[index] ?? [],
      saved.value[index] ?? [],
    )
    // Pressing Save while a pending week is open declares that week, even if
    // it is intentionally empty.
    const completesCurrent = index === props.weekIndex && !setup.value[index]
    if (changed || completesCurrent) {
      weeks.push({
        week_index: index,
        intervals: slotsToIntervals(drafts.value[index] ?? []),
      })
    }
  }

  if (weeks.length > 0) {
    emit('save', weeks)
  }
}

function handleBeforeUnload(event: BeforeUnloadEvent): void {
  if (!dirty.value) return
  event.preventDefault()
  event.returnValue = ''
}

function handleKeydown(event: KeyboardEvent): void {
  if (props.active === false || props.saving || copyOpen.value) return
  if (!(event.ctrlKey || event.metaKey)) return
  if (event.key.toLowerCase() !== 'z') return

  const target = event.target as HTMLElement | null
  if (
    target?.closest(
      'input, textarea, select, [contenteditable="true"]',
    )
  ) {
    return
  }

  event.preventDefault()
  if (event.shiftKey) {
    redo()
  } else {
    undo()
  }
}

onMounted(() => {
  window.addEventListener('beforeunload', handleBeforeUnload)
  window.addEventListener('keydown', handleKeydown)
})
onBeforeUnmount(() => {
  window.removeEventListener('beforeunload', handleBeforeUnload)
  window.removeEventListener('keydown', handleKeydown)
  window.clearTimeout(burstTimer)
})
</script>

<template>
  <v-card
    variant="tonal"
    class="calendar-card"
    :class="{ 'calendar-card--actions': showActionBar }"
  >
    <v-card-item>
      <div class="d-flex align-center flex-wrap ga-2">
        <div>
          <v-card-title class="text-title-large">
            {{ ru.planner.calendarTitle }}
          </v-card-title>
          <v-card-subtitle class="text-wrap">
            {{ ru.planner.calendarSubtitle }}
          </v-card-subtitle>
        </div>
        <v-spacer />
        <v-btn
          v-if="showCopy"
          size="small"
          variant="text"
          color="primary"
          :prepend-icon="mdiContentCopy"
          :disabled="saving"
          @click="requestCopy"
        >
          {{ ru.planner.copyWeek }}
        </v-btn>
        <v-chip
          v-if="showCopy"
          size="small"
          color="primary"
          variant="tonal"
        >
          {{ ru.planner.weekLabel(props.weekIndex) }}
        </v-chip>
        <v-chip
          v-if="dirty"
          size="small"
          color="warning"
          variant="tonal"
          :prepend-icon="mdiCircleEditOutline"
        >
          {{ ru.planner.unsaved }}
        </v-chip>
        <v-chip
          v-else-if="!pending"
          size="small"
          color="success"
          variant="tonal"
          :prepend-icon="mdiCheckCircleOutline"
        >
          {{ ru.planner.configuredBanner }}
        </v-chip>
      </div>
    </v-card-item>

    <v-card-text class="pt-0">
      <v-alert
        v-if="pending"
        type="info"
        variant="tonal"
        density="comfortable"
        class="mb-3"
      >
        {{ ru.planner.pendingBanner }}
      </v-alert>
      <v-alert
        v-else-if="completedEmpty"
        type="info"
        variant="tonal"
        density="comfortable"
        class="mb-3"
      >
        {{ ru.planner.emptyCompletedBanner }}
      </v-alert>

      <div v-if="showPresets" class="preset-block mb-3">
        <p class="text-body-small text-medium-emphasis mb-2">
          {{ ru.planner.presetsTitle }}
          <span class="text-medium-emphasis">— {{ ru.planner.presetsHint }}</span>
        </p>
        <div class="d-flex flex-wrap ga-2">
          <v-btn
            v-for="preset in presets"
            :key="preset.key"
            size="small"
            variant="tonal"
            color="primary"
            :disabled="saving"
            @click="applyPreset(preset)"
          >
            {{ preset.label }}
          </v-btn>
        </div>
      </div>

      <v-alert
        v-if="props.saveError"
        type="error"
        variant="tonal"
        density="comfortable"
        class="mb-3"
        role="alert"
      >
        {{ props.saveError }}
      </v-alert>

      <div class="d-flex flex-wrap align-center ga-3 mb-2">
        <span class="d-inline-flex align-center ga-2 text-body-small">
          <span
            class="legend-swatch"
            :style="{ backgroundColor: props.group.color }"
            aria-hidden="true"
          />
          {{ ru.planner.legendSelected }}
        </span>
        <span class="d-inline-flex align-center ga-2 text-body-small text-medium-emphasis">
          <span class="legend-swatch legend-swatch--blank" aria-hidden="true" />
          {{ ru.planner.legendBlank }}
        </span>
      </div>

      <WeekGrid v-model="activeSlots" :color="props.group.color" />

      <p class="text-body-small text-medium-emphasis mt-2 mb-0">
        {{ ru.planner.hint }}
      </p>
    </v-card-text>
  </v-card>

  <v-slide-y-transition>
    <div
      v-if="showActionBar"
      class="action-bar"
      role="toolbar"
      :aria-label="ru.planner.calendarActions"
    >
      <div class="action-bar__inner">
        <v-btn
          icon
          variant="text"
          :disabled="!canUndo"
          :aria-label="ru.planner.undoHint"
          @click="undo"
        >
          <v-icon :icon="mdiUndo" />
        </v-btn>
        <v-btn
          icon
          variant="text"
          :disabled="!canRedo"
          :aria-label="ru.planner.redoHint"
          @click="redo"
        >
          <v-icon :icon="mdiRedo" />
        </v-btn>
        <v-spacer />
        <v-btn
          variant="text"
          :disabled="!dirty || props.saving"
          @click="resetToSaved"
        >
          {{ ru.planner.reset }}
        </v-btn>
        <v-btn
          color="primary"
          variant="flat"
          :loading="props.saving"
          :disabled="!canSave"
          @click="requestSave"
        >
          {{ props.saving ? ru.planner.saving : ru.planner.save }}
        </v-btn>
      </div>
    </div>
  </v-slide-y-transition>

  <v-dialog v-model="copyOpen" max-width="420">
    <v-card>
      <v-card-title>{{ ru.planner.copyWeekTitle }}</v-card-title>
      <v-card-text>
        {{ ru.planner.copyWeekBody(copySource, copyTargets) }}
      </v-card-text>
      <v-card-actions>
        <v-spacer />
        <v-btn variant="text" @click="copyOpen = false">
          {{ ru.common.cancel }}
        </v-btn>
        <v-btn color="primary" variant="flat" @click="confirmCopy">
          {{ ru.planner.copyWeekConfirm }}
        </v-btn>
      </v-card-actions>
    </v-card>
  </v-dialog>

  <v-snackbar v-model="copiedSnackbar" color="success" :timeout="2500">
    {{ ru.planner.copied }}
  </v-snackbar>
</template>

<style scoped>
.calendar-card {
  border: 1px solid var(--app-border);
}

.calendar-card--actions {
  margin-bottom: calc(84px + env(safe-area-inset-bottom, 0px));
}

.action-bar {
  position: fixed;
  right: 0;
  bottom: 0;
  left: 0;
  z-index: 1000;
  padding: 8px 16px calc(8px + env(safe-area-inset-bottom, 0px));
  border-top: 1px solid var(--app-border);
  background: rgba(var(--v-theme-surface), 0.96);
  box-shadow: 0 -8px 24px var(--app-shadow);
  backdrop-filter: blur(10px);
}

.action-bar__inner {
  display: flex;
  align-items: center;
  gap: 8px;
  max-width: 560px;
  margin: 0 auto;
}

.legend-swatch {
  width: 14px;
  height: 14px;
  border-radius: 4px;
  display: inline-block;
}

.legend-swatch--blank {
  background: var(--app-cell-bg);
  border: 1px solid var(--app-cell-border);
}
</style>
