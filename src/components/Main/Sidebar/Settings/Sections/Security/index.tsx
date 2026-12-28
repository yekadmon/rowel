import { useTranslation } from 'react-i18next'
import { useApp } from '@/store'
import SettingsGroup from '@/components/elements/SettingsGroup'
import MasterPasswordRow from './MasterPasswordRow'
import BiometricRow from './BiometricRow'
import PinRow from './PinRow'
import PinDefaultRow from './PinDefaultRow'
import ReentryRow from './ReentryRow'
import SessionGroup from './SessionGroup'
import GeneratorGroup from './GeneratorGroup'
import RecoveryKit from './RecoveryKit'
import ScreenCaptureGroup from './ScreenCaptureGroup'
import IconsGroup from './IconsGroup'

export default function Security() {
  const { t } = useTranslation()
  const pin = useApp(state => state.status?.pin)

  return (
    <>
      <SettingsGroup label={t('Unlock')}>
        <MasterPasswordRow />
        {pin ? <PinRow gate={pin} /> : <BiometricRow />}
        <PinDefaultRow />
        <ReentryRow />
      </SettingsGroup>
      <RecoveryKit />
      <SessionGroup />
      <ScreenCaptureGroup />
      <IconsGroup />
      <GeneratorGroup />
    </>
  )
}
