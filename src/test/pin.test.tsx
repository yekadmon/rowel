import { describe, expect, it } from 'vitest'
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import Auth from '@/components/Auth'
import LockScreen from '@/components/Auth/LockScreen'
import Security from '@/components/Main/Sidebar/Settings/Sections/Security'
import { EVENTS } from '@/api/events'
import { useApp, usePrefs } from '@/store'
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
  ] as const)('defaults to PIN when enabled and submits only on Enter in %s layout', async (_, Shell) => {
    seedApp({ pin: enrolled })
    mockCommand('unlock_pin', () => ({ entries: [], syncConfigured: false, session: 1 }))
    render(<Shell biometric={false} />)
    expect(input()).toHaveValue('')
    expect(input()).toHaveAttribute('type', 'password')
    await userEvent.type(input(), '012345')
    fireEvent.keyDown(input(), { key: 'Enter', isComposing: true })
    expect(calls('unlock_pin')).toHaveLength(0)
    await userEvent.keyboard('{Enter}')
    expect(calls('unlock_pin')).toEqual([{ pin: '012345' }])
    expect(calls('unlock')).toHaveLength(0)
    await waitFor(() => expect(useApp.getState().flow).toBe('main'))
  })

  it('starts on the master password when configured as the default unlock method', async () => {
    seedApp({ pin: enrolled })
    usePrefs.setState({ pinUnlockDefault: 'password' })
    render(<Auth biometric={false} />)
    await userEvent.type(screen.getByPlaceholderText('Master Password'), 'secret')
    await choosePin()
    expect(input()).toHaveValue('')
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
    await userEvent.type(input(), '001')
    fireEvent.blur(window)
    expect(input()).toHaveValue('')
    await userEvent.type(input(), '002')
    act(() => emitEvent(EVENTS.unlockReset, { epoch: 1 }))
    expect(input()).toHaveValue('')
    await userEvent.type(input(), '003')
    await act(async () => emitEvent(EVENTS.vaultLocked, { epoch: 2 }))
    expect(input()).toHaveValue('')
    expect(calls('unlock_pin')).toHaveLength(0)
  })

  it('does not send onboarding to the lock screen when the OS locks an empty session', () => {
    subscribeToEvents()
    useApp.setState({ flow: 'setup' })
    emitEvent(EVENTS.unlockReset, { epoch: 2 })
    expect(useApp.getState().flow).toBe('setup')
    expect(useApp.getState().lockedAt).toBe(2)
  })

  it('directs an org lockbox to the main lockbox on a blocked PIN', async () => {
    const workspaces = [
      { id: 'default', name: 'Main' },
      { id: 'org1', name: 'Acme', server: 'https://rowel.acme.test' }
    ]
    seedApp({ pin: enrolled, workspaces, activeWorkspace: 'org1' })
    mockCommand('unlock_pin', () => Promise.reject({ kind: 'pinBlocked', message: 'failed' }))
    render(<Auth biometric={false} />)
    await userEvent.type(input(), '012345{Enter}')
    expect(await screen.findByText(/Switch to your main lockbox first/)).toHaveTextContent(
      'avoid a TPM lockout'
    )
    act(() => seedApp({ pin: enrolled, workspaces, activeWorkspace: 'default' }))
    expect(screen.getByPlaceholderText('Master Password')).toHaveValue('')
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
    mockCommandOnce('app_status', () => Promise.reject({ kind: 'other', message: 'offline' }))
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
    mockCommand('app_status', () => Promise.reject({ kind: 'other', message: 'offline' }))
    await userEvent.type(screen.getByLabelText('Master password'), 'owner{Enter}')
    await waitFor(() => expect(screen.queryByText('Disable PIN')).toBeNull())
    expect(screen.queryByText('Default unlock method')).toBeNull()
    expect(screen.queryByText('Ask for master password')).toBeNull()
    expect(calls('disable_pin')).toEqual([{ password: 'wrong' }, { password: 'owner' }])
  })

  it('lets an enrolled user choose whether PIN or master password opens first', async () => {
    seedApp({ pin: enrolled })
    render(<Security />)
    expect(screen.getByTestId('settings-pin-default-pin')).toHaveAttribute('aria-checked', 'true')
    await userEvent.click(screen.getByTestId('settings-pin-default-password'))
    expect(usePrefs.getState().pinUnlockDefault).toBe('password')
    expect(calls('set_settings')).toContainEqual({ patch: { pinUnlockDefault: 'password' } })
  })
})
