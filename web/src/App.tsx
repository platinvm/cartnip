import { useCallback, useEffect, useMemo, useState } from "react"
import { ArrowLeft } from "lucide-react"
import { Details, type PaletteChoice } from "@/components/details"
import { Landing } from "@/components/landing"
import { Tree } from "@/components/tree"
import { Button } from "@/components/ui/button"
import * as rom from "@/lib/rom"
import mark from "../../brand/cartridge.svg"
import wordmark from "../../brand/wordmark.svg"
import sampleUrl from "../../testdata/nested.nds?url"

const parent = (path: string) => path.split("/").slice(0, -1).join("/")
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms))
/** How long the cartridge takes to go in, with a moment to see the light of the console. */
const INSERTING = matchMedia("(prefers-reduced-motion: reduce)").matches ? 0 : 1250

const last = (path: string) => path.split("/").pop()!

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

  const openFile = useCallback(async (file: File) => {
    setError("")
    setBusy(`Opening ${file.name}…`)
    setInserted(true)
    const shown = wait(INSERTING)
    try {
      await rom.open(file)
      const info = await rom.info("")
      if (info.kind === "data") throw new Error(`${file.name} is not a ROM that cartnip knows. It reads .gb, .gbc, .gba, .nds, .3ds, .cci, .cxi and .cia files.`)
      const top = info.holds ? await rom.list("") : []
      await shown
      setLists({ "": top })
      setOpened(new Set())
      setSelected("")
      setReading(false)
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

  const toggle = async (id: string, holds: boolean) => {
    const open = !opened.has(id)
    setOpened((old) => {
      const next = new Set(old)
      if (open) next.add(id)
      else next.delete(id)
      return next
    })
    if (!open || !holds || lists[id]) return
    setBusy("Opening the archive…")
    try {
      const entries = await rom.list(id)
      setLists((old) => ({ ...old, [id]: entries }))
    } catch (e) {
      setError((e as Error).message)
    }
    setBusy("")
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
      const entry = old[parent(path)]?.find((e) => e.key === last(path))
      if (!path || !entry || entry.kind) return old
      const known = { ...entry, kind: info.kind, holds: info.holds }
      return { ...old, [parent(path)]: old[parent(path)].map((e) => (e === entry ? known : e)) }
    })
  }, [])

  const entry = lists[parent(selected)]?.find((e) => e.key === last(selected))

  // The palettes beside a file, the likeliest first: the same name, and then the nearest.
  const palettes = useMemo<PaletteChoice[]>(() => {
    if (entry?.kind !== "ncgr") return []
    const around = lists[parent(selected)]
    const here = around.indexOf(entry)
    const stem = (name: string) => name.replace(/\.[^./]*$/, "")
    return around
      .map((e, i) => ({ e, far: e.name !== entry.name && stem(e.name) === stem(entry.name) ? 0 : Math.abs(i - here) }))
      .filter(({ e }) => e.kind === "nclr")
      .sort((a, b) => a.far - b.far)
      .slice(0, 100)
      .map(({ e }) => ({ path: parent(selected) ? `${parent(selected)}/${e.key}` : e.key, name: e.name }))
  }, [lists, selected, entry])

  if (!game) return <Landing onFile={openFile} onSample={openSample} error={error} busy={busy} over={over} inserted={inserted} />

  const files = lists[""].length > 0
  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-3 bg-[#a5dbad] px-4 py-2 text-[#1d1a26]">
        <img src={mark} alt="" className="pixelated h-[42px] w-[33px]" />
        <img src={wordmark} alt="cartnip" className="hidden h-9 sm:block" />
        <button
          type="button"
          className="min-w-0 flex-1 truncate rounded px-2 py-2 text-left outline-none hover:underline focus-visible:ring-2 focus-visible:ring-[#1d1a26]"
          onClick={() => {
            setSelected("")
            setReading(true)
          }}
        >
          {game.name}
        </button>
        <Button className="h-10" onClick={() => {
            setGame(undefined)
            setError("")
            setInserted(false)
          }}>
          Open another
        </Button>
      </header>
      <p role="status" className={busy || error ? "bg-accent px-4 py-2 text-sm text-accent-foreground" : "sr-only"}>
        {busy || error}
      </p>
      <div className="flex min-h-0 flex-1">
        {files && (
          <div className={`w-full shrink-0 border-r md:block md:w-80 lg:w-96 ${reading ? "hidden" : ""}`}>
            <Tree key={game.id} lists={lists} selected={selected} opened={opened} onRow={onRow} />
          </div>
        )}
        <main className={`min-w-0 flex-1 overflow-y-auto md:block ${files && !reading ? "hidden" : ""}`}>
          {files && (
            <Button variant="ghost" className="mt-2 ml-2 h-11 md:hidden" onClick={() => setReading(false)}>
              <ArrowLeft /> Files
            </Button>
          )}
          <Details key={`${game.id}:${selected}`} path={selected} name={entry?.name ?? game.name} palettes={palettes} onInfo={onInfo} />
        </main>
      </div>
    </div>
  )
}
