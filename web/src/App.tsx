import { Fragment, useCallback, useEffect, useState } from "react"
import { ArrowLeft, ChevronRight } from "lucide-react"
import { Console } from "@/components/console"
import { Details } from "@/components/details"
import { Landing } from "@/components/landing"
import { Tree } from "@/components/tree"
import { Button } from "@/components/ui/button"
import * as rom from "@/lib/rom"
import mark from "../../brand/cartridge.svg"
import wordmarkDark from "../../brand/wordmark-dark.svg"
import wordmark from "../../brand/wordmark.svg"
import sampleUrl from "../../testdata/nested.nds?url"

const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
/** How long the cartridge takes to go in, with a moment to see the light of the console. */
const INSERTING = 1100
const still = () => matchMedia("(prefers-reduced-motion: reduce)").matches

export default function App() {
  const [game, setGame] = useState<{ name: string; id: number }>()
  const [lists, setLists] = useState<Record<string, rom.Entry[]>>({})
  const [opened, setOpened] = useState(new Set<string>())
  const [selected, setSelected] = useState("")
  // On a phone either the files or one of them is in sight.
  const [reading, setReading] = useState(false)
  const [busy, setBusy] = useState("")
  const [error, setError] = useState("")
  const [over, setOver] = useState(false)
  // Whether the cartridge is in the console of the first screen.
  const [inserted, setInserted] = useState(false)
  // Whether the console is coming up with the game on its screen.
  const [entering, setEntering] = useState(false)

  const openFile = useCallback(async (file: File) => {
    setError("")
    setBusy(`Opening ${file.name}…`)
    setInserted(true)
    const shown = wait(still() ? 0 : INSERTING)
    try {
      await rom.open(file)
      const info = await rom.info("")
      if (info.kind === "data")
        throw new Error(`${file.name} is not a ROM that cartnip knows. It reads .gb, .gbc, .gba, .nds, .3ds, .cci, .cxi and .cia files.`)
      const top = info.holds ? await rom.list("") : []
      await shown
      setLists({ "": top })
      setOpened(new Set())
      setSelected("")
      setReading(false)
      setEntering(!still())
      setGame({ name: file.name, id: Date.now() })
    } catch (e) {
      await shown
      setGame(undefined)
      setInserted(false)
      setError((e as Error).message)
    }
    setBusy("")
  }, [])

  const openSample = async () => {
    try {
      await openFile(new File([await (await fetch(sampleUrl)).blob()], "sample.nds"))
    } catch {
      setError("The sample could not be loaded.")
    }
  }

  useEffect(() => {
    const drag = (e: DragEvent) => {
      e.preventDefault()
      setOver(e.type === "dragover")
      if (e.type === "drop" && e.dataTransfer?.files[0]) openFile(e.dataTransfer.files[0])
    }
    const types = ["dragover", "dragleave", "drop"] as const
    types.forEach((t) => window.addEventListener(t, drag))
    return () => types.forEach((t) => window.removeEventListener(t, drag))
  }, [openFile])

  const load = async (path: string) => {
    if (lists[path]) return
    setBusy("Opening the archive…")
    try {
      const entries = await rom.list(path)
      setLists((old) => ({ ...old, [path]: entries }))
    } catch (e) {
      setError((e as Error).message)
    }
    setBusy("")
  }

  const toggle = async (id: string, holds: boolean) => {
    const open = !opened.has(id)
    setOpened((old) => {
      const next = new Set(old)
      if (open) next.add(id)
      else next.delete(id)
      return next
    })
    if (open && holds) await load(id)
  }

  const onRow = (id: string, entry?: rom.Entry) => {
    setError("")
    if (entry) {
      setSelected(id)
      if (!entry.holds) setReading(true)
    }
    if (!entry || entry.holds) toggle(id, !!entry)
  }

  // A file that was too much to look at while listing is known once it is opened.
  const onInfo = useCallback((path: string, info: rom.Info) => {
    setLists((old) => {
      const entry = old[rom.parent(path)]?.find((e) => e.key === rom.last(path))
      if (!path || !entry || entry.kind) return old
      const known = { ...entry, kind: info.kind, holds: info.holds }
      return { ...old, [rom.parent(path)]: old[rom.parent(path)].map((e) => (e === entry ? known : e)) }
    })
  }, [])

  const entry = lists[rom.parent(selected)]?.find((e) => e.key === rom.last(selected))

  /** Shows a file, and opens all that leads to it. */
  const show = async (path: string, found?: rom.Entry) => {
    setSelected(path)
    setReading(true)
    const around = lists[rom.parent(path)] ?? []
    const entry = found ?? around.find((e) => e.key === rom.last(path))
    const open = new Set(opened)
    for (let at = path; at; at = rom.parent(at)) {
      const within = rom.parent(at)
      if (within) open.add(within)
      const folders =
        lists[within]
          ?.find((e) => e.key === rom.last(at))
          ?.name.split("/")
          .slice(0, -1) ?? []
      folders.forEach((_, i) => open.add(`${within}|${folders.slice(0, i + 1).join("/")}/`))
    }
    setOpened(open)
    if (entry?.holds) await load(path)
  }

  // What leads to the file that is shown.
  const trail = selected
    .split("/")
    .filter(Boolean)
    .map((_, i, keys) => {
      const path = keys.slice(0, i + 1).join("/")
      return { path, name: lists[rom.parent(path)]?.find((e) => e.key === keys[i])?.name ?? keys[i] }
    })

  /** Takes the cartridge out, which leads back to the first screen. */
  const eject = () => {
    setGame(undefined)
    setError("")
    setInserted(false)
    setEntering(false)
  }

  const landing = (!game || entering) && (
    <div key="landing" className={entering ? "landing-out fixed inset-0 overflow-hidden" : "h-full overflow-y-auto"}>
      <Landing onFile={openFile} onSample={openSample} error={game ? "" : error} busy={busy} over={over} inserted={inserted} />
    </div>
  )
  if (!game) return <>{landing}</>
  const files = (lists[""]?.length ?? 0) > 0

  return (
    <>
      {landing}
      <Console entering={entering} onEntered={() => setEntering(false)}>
        <div className="flex h-full flex-col bg-background">
          <header className="flex h-16 shrink-0 items-center gap-3 border-b px-4">
            <button
              type="button"
              aria-label="Back to the start"
              className="flex shrink-0 items-center gap-2 rounded-lg outline-none focus-visible:ring-3 focus-visible:ring-ring/50"
              onClick={eject}
            >
              <img src={mark} alt="" className="pixelated h-[42px] w-[33px]" />
              <img src={wordmark} alt="cartnip" className="hidden h-8 lg:block dark:hidden" />
              <img src={wordmarkDark} alt="cartnip" className="hidden h-8 dark:lg:block" />
            </button>
            <nav
              aria-label="Where this file is"
              // The end of a long one is what matters.
              ref={(el) => void (el && (el.scrollLeft = el.scrollWidth))}
              className="flex min-w-0 flex-1 items-center gap-1 overflow-x-auto text-sm whitespace-nowrap"
            >
              {[{ path: "", name: game.name }, ...trail].map((at, i) => (
                <Fragment key={at.path}>
                  {i > 0 && <ChevronRight aria-hidden className="size-4 shrink-0 text-muted-foreground" />}
                  <button
                    type="button"
                    aria-current={at.path === selected ? "page" : undefined}
                    className="rounded-md px-2 py-1.5 text-muted-foreground outline-none hover:bg-muted hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-[current]:font-medium aria-[current]:text-foreground"
                    onClick={() => show(at.path)}
                  >
                    {at.name}
                  </button>
                </Fragment>
              ))}
            </nav>
            <Button variant="outline" className="h-10 px-3.5" onClick={eject}>
              <span className="sm:hidden">Eject</span>
              <span className="hidden sm:inline">Open another</span>
            </Button>
          </header>
          <p role="status" className={busy || error ? "bg-accent px-4 py-2 text-sm text-accent-foreground" : "sr-only"}>
            {busy || error}
          </p>
          <div className="flex min-h-0 flex-1">
            {files && (
              <div className={`w-full shrink-0 border-r bg-muted/50 md:block md:w-80 lg:w-96 ${reading ? "hidden" : ""}`}>
                <Tree key={game.id} lists={lists} selected={selected} opened={opened} onRow={onRow} onShow={show} />
              </div>
            )}
            <main className={`min-w-0 flex-1 overflow-y-auto md:block ${files && !reading ? "hidden" : ""}`}>
              {files && (
                <Button variant="ghost" className="mt-2 ml-2 h-11 md:hidden" onClick={() => setReading(false)}>
                  <ArrowLeft /> Files
                </Button>
              )}
              <Details
                key={`${game.id}:${selected}`}
                path={selected}
                name={entry?.name ?? game.name}
                entry={entry}
                around={lists[rom.parent(selected)] ?? []}
                inside={entry || !selected ? lists[selected] : undefined}
                onOpen={show}
                onInfo={onInfo}
              />
            </main>
          </div>
        </div>
      </Console>
    </>
  )
}
