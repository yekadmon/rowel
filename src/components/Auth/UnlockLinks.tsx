import { useTranslation } from 'react-i18next'
import TextLink from '@/components/Start/shared/TextLink'

interface Props {
  pin: boolean
  togglePin?: () => void
  recover: () => void
}

/** The other way in, under the card, in either layout. */
export default function UnlockLinks({ pin, togglePin, recover }: Props) {
  const { t } = useTranslation()
  return (
    <div className="mt-4 flex flex-wrap justify-center gap-x-5 gap-y-2">
      {togglePin && (
        <TextLink onClick={togglePin}>
          {pin ? t('Use the master password instead') : t('Unlock with PIN')}
        </TextLink>
      )}
      {!pin && (
        <TextLink testid="forgot-password-link" onClick={recover}>
          {t('Forgot password?')}
        </TextLink>
      )}
    </div>
  )
}
