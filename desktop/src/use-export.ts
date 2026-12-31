import { useEffect, useState } from 'react'

export function useExport(pending: boolean) {
  const [progress, setProgress] = useState(0)
  useEffect(() => {
    if (!pending) return
    function busy(e: BeforeUnloadEvent) {
      e.preventDefault()
    }
    window.addEventListener('beforeunload', busy)
    const stop = window.nifrs.onExportProgress(setProgress)
    return () => {
      stop()
      window.removeEventListener('beforeunload', busy)
    }
  }, [pending])
  return { progress, reset: () => setProgress(0) }
}
