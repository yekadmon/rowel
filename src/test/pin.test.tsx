import { describe, expect, it } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import Auth from '@/components/Auth'
import LockScreen from '@/components/Auth/LockScreen'
import Security from '@/components/Main/Sidebar/Settings/Sections/Security'
import { EVENTS } from '@/api/events'
import { useApp } from '@/store'
import { subscribeToEvents } from '@/store/events'
import { emitEvent } from './events'
import { appStatusDefault, calls, mockCommand, mockCommandOnce } from './ipc'
import { seedApp } from './utils'

const enrolled = { available: true, canEnroll: true, enrolled: true }
const off = { available: false, canEnroll: true, enrolled: false }
const button = (name: string) => screen.getByRole('button', { name })
const choosePin = () => userEvent.click(button('Unlock with PIN'))
const input = () => screen.getByLabelText('PIN')

describe('PIN unlock', () => {
  it.each([
    ['wide', Auth],
    ['compact', LockScreen]
  ] as const)('requires explicit selection and submission in %s layout', async (_, Shell) => {
    seedApp({ pin: enrolled })
    mockCommand('unlock_pin', () => ({ entries: [], syncConfigured: false, session: 1 }))
    render(<Shell biometric={false} />)
    await userEvent.type(screen.getByPlaceholderText('Master Password'), 'secret')
    await choosePin()
    expect(input()).toHaveValue('')
    expect(input()).toHaveAttribute('type', 'password')
    await userEvent.type(input(), '012345')
    expect(calls('unlock_pin')).toHaveLength(0)
    await userEvent.keyboard('{Enter}')
    expect(calls('unlock_pin')).toEqual([{ pin: '012345' }])
    expect(calls('unlock')).toHaveLength(0)
    await waitFor(() => expect(useApp.getState().flow).toBe('main'))
  })

  it('offers only the password when re-entry is due or the active lockbox has no sealed key', () => {
    seedApp({ pin: { ...enrolled, passwordDue: 30 } })
    render(<Auth biometric={false} />)
    expect(screen.getByTestId('unlock-status')).toHaveTextContent('every 30 days')
    expect(screen.queryByText('Unlock with PIN')).toBeNull()
    act(() => seedApp({ pin: { ...enrolled, available: false } }))
    expect(screen.queryByText('Unlock with PIN')).toBeNull()
    expect(screen.getByPlaceholderText('Master Password')).toBeEnabled()
  })

  it('keeps the password being typed when the PIN becomes available again', async () => {
    seedApp({ pin: enrolled })
    render(<Auth biometric={false} />)
    await choosePin()
    act(() => seedApp({ pin: { ...enrolled, available: false } }))
    await userEvent.type(screen.getByPlaceholderText('Master Password'), 'secret')
    act(() => seedApp({ pin: enrolled }))
    expect(screen.getByPlaceholderText('Master Password')).toHaveValue('secret')
    expect(button('Unlock with PIN')).toBeEnabled()
  })

  it('never spends a TPM attempt on malformed input, and forgets an incorrect PIN', async () => {
    seedApp({ pin: enrolled })
    mockCommand('unlock_pin', () => Promise.reject({ kind: 'pinInvalid', message: 'failed' }))
    render(<Auth biometric={false} />)
    await choosePin()
    await userEvent.type(input(), '1a2345{Enter}')
    expect(calls('unlock_pin')).toHaveLength(0)
    await userEvent.type(input(), '012345{Enter}')
    expect(await screen.findByText('Incorrect PIN')).toBeInTheDocument()
    expect(input()).toHaveValue('')
    await userEvent.type(input(), '987')
    await userEvent.click(button('Use the master password instead'))
    expect(screen.getByPlaceholderText('Master Password')).toHaveValue('')
    expect(calls('unlock_pin')).toHaveLength(1)
    expect(calls('unlock')).toHaveLength(0)
  })

  it('clears a PIN on blur and on a lock while still on the lock screen', async () => {
    subscribeToEvents()
    seedApp({ pin: enrolled })
    mockCommand('app_status', () => ({ ...appStatusDefault(), pin: enrolled }))
    render(<Auth biometric={false} />)
    await choosePin()
    await userEvent.type(input(), '001')
    fireEvent.blur(window)
    expect(input()).toHaveValue('')
    await userEvent.type(input(), '002')
    await act(async () => emitEvent(EVENTS.vaultLocked, { epoch: 2 }))
    expect(input()).toHaveValue('')
    expect(calls('unlock_pin')).toHaveLength(0)
  })

  it.each([
    ['pinBlocked', /avoid a TPM lockout/],
    ['pinUnavailable', /TPM is unavailable/],
    ['pinStale', /set up your PIN again/],
    ['passwordReentryDue', /every 14 days/]
  ] as const)('falls back to an empty password field on %s', async (kind, reason) => {
    seedApp({ pin: enrolled })
    mockCommand('unlock_pin', () => Promise.reject({ kind, message: 'failed', reentryDays: 14 }))
    render(<Auth biometric={false} />)
    await choosePin()
    await userEvent.type(input(), '012345{Enter}')
    expect(await screen.findByText(reason)).toBeInTheDocument()
    expect(screen.getByPlaceholderText('Master Password')).toHaveValue('')
    expect(calls('unlock')).toHaveLength(0)
    if (kind === 'passwordReentryDue') expect(screen.queryByText('Unlock with PIN')).toBeNull()
  })
})

describe('PIN settings', () => {
  it('requires a matching PIN and a fresh password for setup and changes', async () => {
    seedApp({ pin: off })
    mockCommand('app_status', () => ({ ...appStatusDefault(), pin: enrolled }))
    mockCommand('set_pin', () => undefined)
    render(<Security />)
    for (const label of ['Set PIN', 'Change PIN']) {
      await userEvent.click(button(label))
      await userEvent.type(screen.getByLabelText('New PIN'), '000123')
      await userEvent.type(screen.getByLabelText('Confirm PIN'), '00012')
      expect(screen.getByText('The PINs do not match.')).toBeInTheDocument()
      expect(button(label)).toBeDisabled()
      await userEvent.keyboard('3')
      expect(button(label)).toBeDisabled()
      await userEvent.type(screen.getByLabelText('Master password'), 'owner')
      await userEvent.click(button(label))
      await waitFor(() => expect(button('Change PIN')).toBeEnabled())
      expect(screen.getByText('Ask for master password')).toBeInTheDocument()
    }
    expect(calls('set_pin')).toEqual(Array(2).fill({ pin: '000123', password: 'owner' }))
  })

  it('allows disabling without the TPM but only with the master password', async () => {
    const gate = { ...enrolled, available: false, canEnroll: false }
    seedApp({ pin: gate })
    mockCommand('app_status', () => ({ ...appStatusDefault(), pin: gate }))
    mockCommandOnce('disable_pin', () => Promise.reject({ kind: 'invalidPassword', message: 'failed' }))
    render(<Security />)
    expect(screen.queryByText('Change PIN')).toBeNull()
    await userEvent.click(button('Disable PIN'))
    expect(button('Disable PIN')).toBeDisabled()
    await userEvent.type(screen.getByLabelText('Master password'), 'wrong{Enter}')
    expect(await screen.findByText('Incorrect Master Password')).toBeInTheDocument()
    expect(screen.getByLabelText('Master password')).toHaveValue('')
    mockCommand('disable_pin', () => undefined)
    mockCommand('app_status', () => ({ ...appStatusDefault(), pin: { ...off, canEnroll: false } }))
    await userEvent.type(screen.getByLabelText('Master password'), 'owner{Enter}')
    await waitFor(() => expect(screen.queryByText('Disable PIN')).toBeNull())
    expect(screen.queryByText('Ask for master password')).toBeNull()
    expect(calls('disable_pin')).toEqual([{ password: 'wrong' }, { password: 'owner' }])
  })
})
