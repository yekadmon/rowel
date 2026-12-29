import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import type { TFunction } from 'i18next'
import {
  browserPickCustomBrowserFolder,
  type BrowserFamily,
  type CustomBrowserStatus
} from '@/api/browser'
import { describeError } from '@/api/errors'
import { cx } from '@/utils/cx'
import Button from '@/components/elements/Button'
import Chip, { type ChipTone } from '@/components/elements/Chip'
import Field from '@/components/elements/Field'
import Note from '@/components/elements/Note'
import Segmented from '@/components/elements/Segmented'
import SettingsGroup from '@/components/elements/SettingsGroup'
import SettingsRow from '@/components/elements/SettingsRow'
import { inputClass } from '@/components/elements/formStyles'
import { verbatimInput } from '@/components/elements/inputProps'
import { FolderGlyph, PlusGlyph } from '@/components/Main/icons'

const FAMILY_OPTIONS: { value: BrowserFamily; label: string }[] = [
  { value: 'chromium', label: 'Chromium' },
  { value: 'firefox', label: 'Firefox' }
]

const statusBadge = (
  t: TFunction,
  custom: CustomBrowserStatus,
  enabled: boolean
): { label: string; tone: ChipTone } => {
  if (!custom.detected) return { label: t('Not found'), tone: 'neutral' }
  if (!enabled) return { label: t('Detected'), tone: 'neutral' }
  if (custom.hostConflict) return { label: t('Another host is registered here'), tone: 'bad' }
  if (!custom.installed) return { label: t('Could not be set up'), tone: 'bad' }
  return { label: t('Ready'), tone: 'good' }
}

// User-configured browser profile or NativeMessagingHosts directories, managed
// beside the built-in browsers. Supports both Chromium-family and Firefox-family
// manifest layouts, direct text entry (for hidden/custom profile folders) and
// the native folder picker.
export default function CustomBrowsers({
  customBrowsers,
  enabled,
  busy,
  onAdd,
  onRemove
}: {
  customBrowsers: CustomBrowserStatus[]
  enabled: boolean
  busy: boolean
  onAdd: (path: string, label: string, family: BrowserFamily) => Promise<void>
  onRemove: (path: string) => Promise<void>
}) {
  const { t } = useTranslation()
  const [open, setOpen] = useState(false)
  const [path, setPath] = useState('')
  const [label, setLabel] = useState('')
  const [family, setFamily] = useState<BrowserFamily>('chromium')
  const [picking, setPicking] = useState(false)
  const [submitting, setSubmitting] = useState(false)
  const [formError, setFormError] = useState<string | null>(null)
  const [feedback, setFeedback] = useState<string | null>(null)

  const resetForm = () => {
    setPath('')
    setLabel('')
    setFamily('chromium')
    setFormError(null)
    setOpen(false)
  }

  const toggleOpen = () => {
    if (open) {
      resetForm()
    } else {
      setFeedback(null)
      setFormError(null)
      setOpen(true)
    }
  }

  const browse = async () => {
    setPicking(true)
    setFormError(null)
    try {
      const chosen = await browserPickCustomBrowserFolder()
      if (chosen) setPath(chosen)
    } catch (reason) {
      setFormError(describeError(reason))
    } finally {
      setPicking(false)
    }
  }

  const submit = async () => {
    const trimmed = path.trim()
    if (!trimmed || submitting || busy) return
    setSubmitting(true)
    setFormError(null)
    setFeedback(null)
    try {
      await onAdd(trimmed, label.trim(), family)
      const shown = label.trim() || trimmed
      resetForm()
      setFeedback(t('Added {{label}}', { label: shown }))
    } catch (reason) {
      setFormError(describeError(reason))
    } finally {
      setSubmitting(false)
    }
  }

  const remove = async (custom: CustomBrowserStatus) => {
    setFeedback(null)
    setFormError(null)
    try {
      await onRemove(custom.path)
      setFeedback(t('Removed {{label}}', { label: custom.label }))
    } catch (reason) {
      setFormError(describeError(reason))
    }
  }

  return (
    <SettingsGroup label={t('Custom browser paths')}>
      {customBrowsers.map(custom => {
        const badge = statusBadge(t, custom, enabled)
        return (
          <SettingsRow
            key={`${custom.family}:${custom.path}`}
            testid="settings-custom-browser"
            icon={<FolderGlyph size={16} />}
            iconActive={enabled && custom.installed}
            label={
              <span className="inline-flex flex-wrap items-center gap-1.5">
                <span data-testid="settings-custom-browser-label">{custom.label}</span>
                <Chip tone="neutral" testid="settings-custom-browser-family">
                  {custom.family === 'firefox' ? 'Firefox' : 'Chromium'}
                </Chip>
                <Chip tone={badge.tone} dot testid="settings-custom-browser-status">
                  {badge.label}
                </Chip>
              </span>
            }
            description={
              <div className="flex flex-col gap-0.5">
                <span className="font-mono break-all" data-testid="settings-custom-browser-path">
                  {custom.path}
                </span>
                {enabled && custom.installed && custom.conflict && (
                  <span data-testid="settings-custom-browser-conflict">
                    {t('KeePassXC-Browser here connects to KeePassXC')}
                  </span>
                )}
              </div>
            }
            control={
              <Button
                variant="pale-danger"
                size="md"
                disabled={busy}
                onClick={() => void remove(custom)}
                testid="settings-custom-browser-remove"
              >
                {t('Remove')}
              </Button>
            }
          />
        )
      })}
      <SettingsRow
        testid="settings-custom-browser-add-row"
        icon={<PlusGlyph />}
        label={t('Add path')}
        description={t(
          'Register {{appName}} with browsers using custom profile or NativeMessagingHosts folders.'
        )}
        control={
          <Button
            variant="pale"
            size="md"
            disabled={busy || submitting}
            expanded={open}
            onClick={toggleOpen}
            testid="settings-custom-browser-add-toggle"
          >
            {open ? t('Cancel') : t('Add path')}
          </Button>
        }
      >
        {!open && feedback && (
          <Note tone="good" testid="settings-custom-browser-feedback">
            {feedback}
          </Note>
        )}
        {!open && formError && (
          <Note tone="bad" testid="settings-custom-browser-error">
            {formError}
          </Note>
        )}
        {open && (
          <div className="grid animate-unfold">
            <div className="min-h-0 overflow-hidden">
              <div className="flex flex-col gap-3 pt-1">
                <Field id="custom-browser-path" label={t('Profile or manifest folder')}>
                  <div className="flex items-center gap-2">
                    <input
                      id="custom-browser-path"
                      type="text"
                      {...verbatimInput}
                      autoFocus
                      className={cx(inputClass, 'font-mono', formError && 'border-bad')}
                      data-testid="settings-custom-browser-path-input"
                      placeholder={
                        family === 'firefox' ? '~/.librewolf' : '~/.config/my-chromium'
                      }
                      value={path}
                      disabled={busy || submitting}
                      onChange={event => {
                        setPath(event.target.value)
                        if (formError) setFormError(null)
                      }}
                      onKeyDown={event => {
                        if (event.key === 'Enter' && !event.repeat) void submit()
                      }}
                    />
                    <Button
                      variant="pale"
                      size="lg"
                      disabled={busy || submitting || picking}
                      loading={picking}
                      onClick={() => void browse()}
                      testid="settings-custom-browser-browse"
                      className="flex-none"
                    >
                      {t('Browse…')}
                    </Button>
                  </div>
                  <Note>
                    {t('Accepts a browser profile directory or its NativeMessagingHosts folder.')}
                  </Note>
                </Field>

                <div className="flex flex-wrap items-end gap-3">
                  <div className="min-w-44 flex-1">
                    <Field id="custom-browser-label" label={t('Label (optional)')}>
                      <input
                        id="custom-browser-label"
                        type="text"
                        className={inputClass}
                        data-testid="settings-custom-browser-label-input"
                        placeholder={t('Derived from folder name')}
                        value={label}
                        disabled={busy || submitting}
                        onChange={event => setLabel(event.target.value)}
                        onKeyDown={event => {
                          if (event.key === 'Enter' && !event.repeat) void submit()
                        }}
                      />
                    </Field>
                  </div>
                  <div className="flex-none">
                    <Field id="custom-browser-family" label={t('Browser family')}>
                      <Segmented
                        options={FAMILY_OPTIONS}
                        value={family}
                        onChange={setFamily}
                        name={t('Browser family')}
                        testidPrefix="settings-custom-browser-family"
                      />
                    </Field>
                  </div>
                </div>

                {formError && (
                  <Note tone="bad" testid="settings-custom-browser-error">
                    {formError}
                  </Note>
                )}

                <div className="flex items-center justify-end gap-2 pt-1">
                  <Button
                    variant="pale"
                    size="md"
                    disabled={submitting}
                    onClick={resetForm}
                    testid="settings-custom-browser-cancel"
                  >
                    {t('Cancel')}
                  </Button>
                  <Button
                    variant="primary"
                    size="md"
                    loading={submitting}
                    disabled={busy || !path.trim()}
                    onClick={() => void submit()}
                    testid="settings-custom-browser-submit"
                  >
                    {t('Add')}
                  </Button>
                </div>
              </div>
            </div>
          </div>
        )}
      </SettingsRow>
    </SettingsGroup>
  )
}
