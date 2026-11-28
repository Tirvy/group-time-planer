import { mount } from '@vue/test-utils'
import { describe, expect, it } from 'vitest'
import { createVuetify } from 'vuetify'
import * as components from 'vuetify/components'
import * as directives from 'vuetify/directives'

import CalendarEditor from './CalendarEditor.vue'
import type { GroupDto, PreferencesResponse } from '../types/api'

const vuetify = createVuetify({ components, directives })

const overlayStub = {
  props: ['modelValue'],
  template: '<div v-if="modelValue" class="overlay-stub"><slot /></div>',
}

function group(): GroupDto {
  return {
    id: '1',
    name: 'Рейд',
    role: 'owner',
    color: '#4DD0E1',
    member_count: 1n,
    planning_weeks: 2,
    setup_completed: false,
  }
}

function week(weekIndex: number, setupCompleted: boolean) {
  return {
    week_index: weekIndex,
    start_date: weekIndex === 0 ? '2026-11-16' : '2026-11-23',
    end_date: weekIndex === 0 ? '2026-11-22' : '2026-11-29',
    setup_completed: setupCompleted,
    intervals: [],
  }
}

function preferences(setupCompleted = false): PreferencesResponse {
  return {
    group_id: '1',
    timezone: 'Europe/Berlin',
    planning_weeks: 2,
    plan_start_date: '2026-11-16',
    current_week_index: 0,
    plan_expired: false,
    weeks: [week(0, setupCompleted), week(1, setupCompleted)],
  }
}

function mountEditor(
  setupCompleted = false,
  weekIndex = 0,
) {
  return mount(CalendarEditor, {
    props: {
      group: group(),
      preferences: preferences(setupCompleted),
      weekIndex,
      saving: false,
      saveError: null,
    },
    global: {
      plugins: [vuetify],
      stubs: {
        VDialog: overlayStub,
        VSnackbar: overlayStub,
      },
    },
    attachTo: document.body,
  })
}

describe('CalendarEditor first run', () => {
  it('offers presets and save controls before any slot is selected', () => {
    const wrapper = mountEditor()
    const presetButtons = wrapper.findAll('.preset-block button')

    expect(wrapper.text()).toContain('Быстрый старт')
    expect(presetButtons).toHaveLength(3)

    const actionBar = wrapper.find('.action-bar')
    expect(actionBar.exists()).toBe(true)
    expect(actionBar.text()).toContain('Сохранить')

    wrapper.unmount()
  })

  it('saves an empty pending week without requiring a selection', async () => {
    const wrapper = mountEditor()
    const save = wrapper
      .findAll('.action-bar button')
      .find((button) => button.text().includes('Сохранить'))

    expect(save).toBeDefined()
    await save!.trigger('click')

    expect(wrapper.emitted('save')?.at(-1)).toEqual([
      [{ week_index: 0, intervals: [] }],
    ])
    wrapper.unmount()
  })

  it('prefills the grid from a preset and supports undo and redo', async () => {
    const wrapper = mountEditor()
    await wrapper.findAll('.preset-block button')[0]!.trigger('click')

    // Weekdays 19:00–22:00: five days with six half-hour slots each.
    expect(wrapper.findAll('button.slot.slot--selected')).toHaveLength(30)
    expect(wrapper.emitted('dirty')?.at(-1)).toEqual([true])

    await wrapper.find('button[aria-label="Отменить (Ctrl+Z)"]').trigger('click')
    expect(wrapper.findAll('button.slot.slot--selected')).toHaveLength(0)

    await wrapper
      .find('button[aria-label="Повторить (Ctrl+Shift+Z)"]')
      .trigger('click')
    expect(wrapper.findAll('button.slot.slot--selected')).toHaveLength(30)

    wrapper.unmount()
  })

  it('copies the current week to every other planned week', async () => {
    const wrapper = mountEditor()
    await wrapper.findAll('.preset-block button')[0]!.trigger('click')

    await wrapper
      .findAll('.v-card-item button')
      .find((button) => button.text().includes('Скопировать неделю'))!
      .trigger('click')
    await wrapper
      .findAll('.overlay-stub button')
      .find((button) => button.text().includes('Скопировать'))!
      .trigger('click')

    await wrapper.setProps({ weekIndex: 1 })
    expect(wrapper.findAll('button.slot.slot--selected')).toHaveLength(30)

    wrapper.unmount()
  })

  it('saves every dirty planned week after a copy', async () => {
    const wrapper = mountEditor()
    await wrapper.findAll('.preset-block button')[0]!.trigger('click')

    await wrapper
      .findAll('.v-card-item button')
      .find((button) => button.text().includes('Скопировать неделю'))!
      .trigger('click')
    await wrapper
      .findAll('.overlay-stub button')
      .find((button) => button.text().includes('Скопировать'))!
      .trigger('click')

    const save = wrapper
      .findAll('.action-bar button')
      .find((button) => button.text().includes('Сохранить'))
    await save!.trigger('click')

    const weeks = wrapper.emitted('save')?.at(-1)?.[0] as Array<{
      week_index: number
      intervals: unknown[]
    }>
    expect(weeks.map((week) => week.week_index)).toEqual([0, 1])
    expect(weeks[0]?.intervals).toHaveLength(5)
    expect(weeks[1]?.intervals).toHaveLength(5)

    wrapper.unmount()
  })

  it('hides presets and save controls when every week is configured', () => {
    const wrapper = mountEditor(true)

    expect(wrapper.find('.preset-block').exists()).toBe(false)
    expect(wrapper.find('.action-bar').exists()).toBe(false)

    wrapper.unmount()
  })
})
