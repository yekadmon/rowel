import { useTranslation } from 'react-i18next'
import type { PinUnlockDefault } from '@/api/app'
import { useApp, usePrefs, setPref } from '@/store'
import SettingsRow from '@/components/elements/SettingsRow'
import Segmented from '@/components/elements/Segmented'
import { KeyGlyph } from '@/components/Main/icons'

/** Shown while PIN unlock is enrolled so the user can choose which prompt opens first. */
export default function PinDefaultRow() {
  const { t } = useTranslation()
  const enrolled = useApp(state => state.status?.pin?.enrolled)
  const value = usePrefs(state => state.pinUnlockDefault)

  if (!enrolled) return null

  const label = t('Default unlock method')

  return (
    <SettingsRow
      label={label}
      icon={<KeyGlyph size={16} />}
      description={t('Which prompt Rowel shows first when PIN unlock is available')}
      control={
        <Segmented
          name={label}
          options={[
            { value: 'pin', label: t('PIN') },
            { value: 'password', label: t('Master password') }
          ]}
          value={value}
          onChange={next => setPref('pinUnlockDefault', next as PinUnlockDefault)}
          testidPrefix="settings-pin-default"
        />
      }
    />
  )
}
