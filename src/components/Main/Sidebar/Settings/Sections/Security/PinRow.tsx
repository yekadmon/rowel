import { useId, useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { AppStatus } from '@/api/app'
import { disablePin, setPin } from '@/api/auth'
import { describeError } from '@/api/errors'
import { validPin } from '@/lib/pin'
import { lockSettings, recordPinEnrollment, refreshApp, useApp } from '@/store'
import Button from '@/components/elements/Button'
import Field from '@/components/elements/Field'
import Note from '@/components/elements/Note'
import SettingsRow from '@/components/elements/SettingsRow'
import { inputClass } from '@/components/elements/formStyles'
import { verbatimInput } from '@/components/elements/inputProps'
import { LockGlyph } from '@/components/Main/icons'

type Action = 'set' | 'disable'
const EMPTY = { password: '', pin: '', repeat: '' }

/** Linux only. A missing or inaccessible TPM must never prevent opting out. */
export default function PinRow({ gate }: { gate: NonNullable<AppStatus['pin']> }) {
  const { t } = useTranslation()
  const id = useId()
  const [action, setAction] = useState<Action | null>(null)
  const [values, setValues] = useState(EMPTY)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [saved, setSaved] = useState(false)
  const { pin, repeat, password } = values
  const setting = action === 'set'
  const ready =
    !!password && (setting ? gate.canEnroll && validPin(pin) && pin === repeat : gate.enrolled)
  const setLabel = gate.enrolled ? t('Change PIN') : t('Set PIN')

  const edit = (next: Action | null) => {
    setValues(EMPTY)
    setError(null)
    setSaved(false)
    setAction(next)
  }

  const submit = async () => {
    if (!action || !ready || busy) return
    const session = useApp.getState().locks
    setBusy(true)
    lockSettings(true)
    setError(null)
    setValues(EMPTY)
    try {
      if (setting) await setPin(password, pin)
      else await disablePin(password)
      recordPinEnrollment(session, setting)
      setAction(null)
      setSaved(true)
    } catch (err) {
      setError(describeError(err) || t('Something went wrong'))
    } finally {
      await refreshApp()
      if (useApp.getState().locks === session) lockSettings(false)
      setBusy(false)
    }
  }

  const field = (name: keyof typeof EMPTY, label: string) => (
    <Field id={`${id}-${name}`} label={label}>
      <input
        id={`${id}-${name}`}
        type="password"
        inputMode={name === 'password' ? undefined : 'numeric'}
        {...verbatimInput}
        className={inputClass}
        value={values[name]}
        disabled={busy}
        onChange={event => {
          setError(null)
          setValues({ ...values, [name]: event.target.value })
        }}
        onKeyDown={event => {
          if (event.key === 'Enter' && !event.repeat && !event.nativeEvent.isComposing)
            void submit()
        }}
      />
    </Field>
  )

  return (
    <SettingsRow
      label={t('Unlock with PIN')}
      icon={<LockGlyph size={16} />}
      iconActive={gate.enrolled}
      description={
        gate.canEnroll
          ? t(
              'Your PIN opens this vault only on this device. Keep your master password for recovery.'
            )
          : t('PIN unlock requires a supported vault and access to a TPM 2.0 device.')
      }
      control={
        action ? (
          <Button size="md" variant="pale" disabled={busy} onClick={() => edit(null)}>
            {t('Cancel')}
          </Button>
        ) : (gate.canEnroll || gate.enrolled) && (
          <div className="flex flex-wrap gap-2">
            {gate.canEnroll && (
              <Button size="md" variant="pale" disabled={busy} onClick={() => edit('set')}>
                {setLabel}
              </Button>
            )}
            {gate.enrolled && (
              <Button
                size="md"
                variant="pale-danger"
                disabled={busy}
                onClick={() => edit('disable')}
              >
                {t('Disable PIN')}
              </Button>
            )}
          </div>
        )
      }
    >
      {(action || saved || gate.enrolled) && (
        <>
          {action && (
            <div className="flex max-w-sm animate-fade flex-col gap-3">
              {setting && (
                <>
                  <Note>
                    {t('Incorrect PINs count toward the TPM limit shared by all apps on this device.')}
                  </Note>
                  {field('pin', t('New PIN'))}
                  <Note tone={pin && !validPin(pin) ? 'bad' : 'muted'}>
                    {t('Use 6–12 digits for your PIN.')}
                  </Note>
                  {field('repeat', t('Confirm PIN'))}
                  {repeat && repeat !== pin && <Note tone="bad">{t('The PINs do not match.')}</Note>}
                </>
              )}
              {field('password', t('Master password'))}
              {error && <Note tone="bad">{error}</Note>}
              <div>
                <Button
                  variant={setting ? 'primary' : 'danger'}
                  disabled={!ready}
                  loading={busy}
                  onClick={() => void submit()}
                >
                  {setting ? setLabel : t('Disable PIN')}
                </Button>
              </div>
            </div>
          )}
          {saved && <Note tone="good">{t('Saved')}</Note>}
          {(setting || gate.enrolled) && (
            <Note className={action || saved ? 'mt-2' : undefined}>
              {t(
                'Changing your master password turns off PIN unlock. Creating, replacing or removing a recovery kit can also turn it off.'
              )}
            </Note>
          )}
        </>
      )}
    </SettingsRow>
  )
}
