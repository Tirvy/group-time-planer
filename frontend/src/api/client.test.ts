import { afterEach, describe, expect, it, vi } from 'vitest'

import {
  ApiError,
  authenticate,
  fetchBestTime,
  savePreferences,
} from './client'

const fetchMock = vi.fn()

vi.stubGlobal('fetch', fetchMock)

afterEach(() => {
  fetchMock.mockReset()
})

function jsonResponse(body: unknown, status = 200): Response {
  return new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  })
}

function requestInit(call = 0): RequestInit {
  return (fetchMock.mock.calls[call]?.[1] ?? {}) as RequestInit
}

function requestHeaders(call = 0): Record<string, string> {
  return (requestInit(call).headers ?? {}) as Record<string, string>
}

describe('api client', () => {
  it('exchanges initData for the user profile', async () => {
    fetchMock.mockResolvedValue(
      jsonResponse({ user: { telegram_id: '42', timezone_set: false } }),
    )

    const response = await authenticate('query_id=abc&hash=def')

    expect(fetchMock).toHaveBeenCalledWith(
      '/api/auth/telegram',
      expect.objectContaining({ method: 'POST' }),
    )
    expect(requestInit().body).toBe(
      JSON.stringify({ initData: 'query_id=abc&hash=def' }),
    )
    expect(response.user.telegram_id).toBe('42')
  })

  it('sends validated initData as the tma authorization header', async () => {
    fetchMock.mockResolvedValue(jsonResponse({ intervals: [] }))

    await fetchBestTime('signed-init-data', '7')

    expect(fetchMock.mock.calls[0]?.[0]).toBe('/api/groups/7/best-time')
    expect(requestHeaders().Authorization).toBe('tma signed-init-data')
  })

  it('passes the selected planned week to calendar reads', async () => {
    fetchMock.mockResolvedValue(jsonResponse({}))

    await fetchBestTime('init', '7', 2)

    expect(fetchMock.mock.calls[0]?.[0]).toBe(
      '/api/groups/7/best-time?week=2',
    )
  })

  it('saves multiple planned weeks in one request', async () => {
    fetchMock.mockResolvedValue(jsonResponse({ weeks: [] }))

    await savePreferences('init', '7', [
      { week_index: 0, intervals: [] },
      {
        week_index: 1,
        intervals: [{ weekday: 1, start_minute: 600, end_minute: 660 }],
      },
    ])

    expect(requestInit().method).toBe('PUT')
    expect(requestInit().body).toBe(
      JSON.stringify({
        weeks: [
          { week_index: 0, intervals: [] },
          {
            week_index: 1,
            intervals: [{ weekday: 1, start_minute: 600, end_minute: 660 }],
          },
        ],
      }),
    )
  })

  it('maps error envelopes to a stable ApiError', async () => {
    fetchMock.mockResolvedValue(
      jsonResponse(
        { error: { code: 'NOT_A_MEMBER', message: 'no access' } },
        403,
      ),
    )

    await expect(fetchBestTime('init', '7')).rejects.toMatchObject({
      name: 'ApiError',
      code: 'NOT_A_MEMBER',
      status: 403,
    })
  })

  it('reports network failures instead of leaking fetch errors', async () => {
    fetchMock.mockRejectedValue(new TypeError('failed to fetch'))

    const error = await fetchBestTime('init', '7').catch((caught) => caught)

    expect(error).toBeInstanceOf(ApiError)
    expect(error.code).toBe('NETWORK_ERROR')
    expect(error.status).toBeNull()
  })
})
