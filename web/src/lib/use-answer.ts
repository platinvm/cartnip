import { useEffect, useRef, useState } from "react"

/** An answer of cartnip, asked again when the key changes. An old one is never shown for a new key. */
export function useAnswer<T>(key: string, ask: () => Promise<T>) {
  const [state, setState] = useState<{ key: string; value?: T; error?: string }>({ key: "" })
  const latest = useRef(ask)
  useEffect(() => {
    latest.current = ask
  })
  useEffect(() => {
    let current = true
    latest.current().then(
      (value) => current && setState({ key, value }),
      (e: Error) => current && setState({ key, error: e.message })
    )
    return () => void (current = false)
  }, [key])
  return state.key === key ? state : { key }
}
