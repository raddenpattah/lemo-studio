import { AlertCircle, RefreshCw } from 'lucide-react'

interface StatusNoticeProps {
  message: string
  onRetry?: () => void
}

export function StatusNotice({ message, onRetry }: StatusNoticeProps) {
  return (
    <div className="storage-notice" role="status">
      <AlertCircle size={17} aria-hidden="true" />
      <span>{message}</span>
      {onRetry && (
        <button className="text-button" onClick={onRetry} type="button">
          <RefreshCw size={13} aria-hidden="true" />
          Try again
        </button>
      )}
    </div>
  )
}
