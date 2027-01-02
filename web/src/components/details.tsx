import { type ReactNode, useEffect, useRef, useState } from "react"
import { ArrowLeft, ArrowRight, Download, Play } from "lucide-react"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import * as rom from "@/lib/rom"

/** An answer of cartnip, asked again when the key changes. An old one is never shown for a new key. */
function useAnswer<T>(key: string, ask: () => Promise<T>) {
  const [state, setState] = useState<{ key: string; value?: T; error?: string }>({ key: "" })
  const latest = useRef(ask)
  latest.current = ask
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

function Section({ title, actions, children }: { title: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="border-t pt-5">
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <h2 className="font-heading text-xl">{title}</h2>
        <div className="flex flex-wrap items-center gap-2">{actions}</div>
      </div>
      {children}
    </section>
  )
}

function Problem({ children }: { children: ReactNode }) {
  return <p className="text-sm text-destructive">{children}</p>
}

/** Arrows to go through a number of things. */
function Steps({ at, count, name, onChange }: { at: number; count: number; name: string; onChange: (at: number) => void }) {
  return (
    <>
      <Button variant="outline" size="icon" aria-label={`Previous ${name}`} disabled={at === 0} onClick={() => onChange(at - 1)}>
        <ArrowLeft />
      </Button>
      <span className="text-sm tabular-nums">
        {at + 1} of {count}
      </span>
      <Button variant="outline" size="icon" aria-label={`Next ${name}`} disabled={at + 1 >= count} onClick={() => onChange(at + 1)}>
        <ArrowRight />
      </Button>
    </>
  )
}

export interface PaletteChoice {
  path: string
  name: string
}

function Picture({ path, info, name, palettes }: { path: string; info: rom.Info; name: string; palettes: PaletteChoice[] }) {
  const [index, setIndex] = useState(0)
  const [palette, setPalette] = useState(palettes[0]?.path ?? "")
  const canvas = useRef<HTMLCanvasElement>(null)
  const { value, error } = useAnswer(`${path}:${index}:${palette}`, () => rom.image(path, index, palette))
  useEffect(() => {
    if (!value || !canvas.current) return
    canvas.current.width = value.width
    canvas.current.height = value.height
    canvas.current.getContext("2d")!.putImageData(value, 0, 0)
  }, [value])
  // The largest whole number of times that the picture fits.
  const scale = value ? Math.max(1, Math.min(16, Math.floor(512 / Math.max(value.width, value.height)))) : 1

  return (
    <Section
      title={info.images.length > 1 ? "Pictures" : "Picture"}
      actions={
        <>
          {info.images.length > 1 && <Steps at={index} count={info.images.length} name="picture" onChange={setIndex} />}
          <Button
            variant="outline"
            disabled={!value}
            onClick={() => canvas.current!.toBlob((b) => b && rom.save(b, `${name}-${index}.png`))}
          >
            <Download /> PNG
          </Button>
        </>
      }
    >
      {info.kind === "ncgr" && (
        <label className="mb-3 flex flex-wrap items-center gap-2 text-sm">
          Colours from
          <select
            id="palette"
            className="h-9 max-w-full min-w-0 rounded-md border border-input bg-background px-2"
            value={palette}
            onChange={(e) => setPalette(e.target.value)}
          >
            <option value="">none (greys)</option>
            {palettes.map((p) => (
              <option key={p.path} value={p.path}>
                {p.name}
              </option>
            ))}
          </select>
        </label>
      )}
      {error ? (
        <Problem>{error}</Problem>
      ) : (
        <div className="max-h-[32rem] overflow-auto">
          <canvas
            ref={canvas}
            role="img"
            aria-label={info.images[index]}
            className="checks pixelated block max-w-none"
            style={value && { width: value.width * scale, height: value.height * scale }}
          />
        </div>
      )}
      {info.images.length > 1 && <p className="mt-2 text-sm text-muted-foreground">{info.images[index]}</p>}
    </Section>
  )
}

function Sounds({ path, count, name }: { path: string; count: number; name: string }) {
  const [playing, setPlaying] = useState<{ index: number; url: string }>()
  const [error, setError] = useState("")
  const [page, setPage] = useState(0)
  useEffect(() => () => void (playing && URL.revokeObjectURL(playing.url)), [playing])
  const play = async (index: number) => {
    try {
      setError("")
      setPlaying({ index, url: URL.createObjectURL(await rom.sound(path, index)) })
    } catch (e) {
      setError((e as Error).message)
    }
  }
  const pages = Math.ceil(count / 60)
  const first = page * 60
  return (
    <Section title="Sounds" actions={pages > 1 && <Steps at={page} count={pages} name="page of sounds" onChange={setPage} />}>
      <div className="flex flex-wrap gap-2">
        {Array.from({ length: Math.min(60, count - first) }, (_, i) => first + i).map((i) => (
          <Button key={i} variant={playing?.index === i ? "default" : "secondary"} className="h-10 min-w-16 tabular-nums" onClick={() => play(i)}>
            <Play /> {i + 1}
          </Button>
        ))}
      </div>
      {error && <Problem>{error}</Problem>}
      {playing && (
        <div className="mt-4 flex flex-wrap items-center gap-3">
          <audio key={playing.url} src={playing.url} controls autoPlay className="max-w-full" />
          <Button
            variant="outline"
            onClick={async () => rom.save(await rom.sound(path, playing.index), `${name}-${playing.index + 1}.wav`)}
          >
            <Download /> WAV
          </Button>
        </div>
      )}
    </Section>
  )
}

function Messages({ path }: { path: string }) {
  const { value, error } = useAnswer(path, () => rom.text(path))
  return (
    <Section title="Messages">
      {error && <Problem>{error}</Problem>}
      <dl className="max-h-[32rem] space-y-3 overflow-auto">
        {value?.slice(0, 500).map(([label, text], i) => (
          <div key={i}>
            <dt className="text-xs text-muted-foreground">{label || i}</dt>
            <dd className="whitespace-pre-wrap">{text}</dd>
          </div>
        ))}
      </dl>
      {value && value.length > 500 && <p className="mt-2 text-sm text-muted-foreground">The first 500 of {value.length} messages.</p>}
    </Section>
  )
}

const PAGE = 256

function Hex({ path, size }: { path: string; size: number }) {
  const [page, setPage] = useState(0)
  const { value, error } = useAnswer(`${path}:${page}`, () => rom.bytes(path, page * PAGE, PAGE))
  const data = value && new Uint8Array(value)
  const lines = []
  for (let at = 0; data && at < data.length; at += 16) {
    const row = [...data.subarray(at, at + 16)]
    const hex = row.map((b) => b.toString(16).padStart(2, "0")).join(" ")
    const ascii = row.map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : ".")).join("")
    lines.push(`${(page * PAGE + at).toString(16).padStart(8, "0")}  ${hex.padEnd(47)}  ${ascii}`)
  }
  const pages = Math.ceil(size / PAGE)
  return (
    <Section title="Bytes" actions={pages > 1 && <Steps at={page} count={pages} name="page of bytes" onChange={setPage} />}>
      {error && <Problem>{error}</Problem>}
      <pre className="overflow-x-auto rounded-md bg-muted p-3 font-mono text-[13px] leading-5">
        {lines.join("\n") || (size ? " " : "This file is empty.")}
      </pre>
    </Section>
  )
}

interface Props {
  path: string
  name: string
  palettes: PaletteChoice[]
  /** Called with what the file turned out to be. */
  onInfo: (path: string, info: rom.Info) => void
}

export function Details({ path, name, palettes, onInfo }: Props) {
  const { value: info, error } = useAnswer(`info:${path}`, () => rom.info(path))
  const [saving, setSaving] = useState("")
  useEffect(() => {
    if (info) onInfo(path, info)
  }, [path, info, onInfo])

  const download = async () => {
    setSaving("Reading…")
    try {
      rom.save(await rom.whole(path, info!.size), name)
      setSaving("")
    } catch (e) {
      setSaving((e as Error).message)
    }
  }
  return (
    <article className="space-y-6 p-4 md:p-8">
      <header className="space-y-3">
        <h1 className="font-heading text-3xl leading-tight [overflow-wrap:anywhere]">{name}</h1>
        {error && <Problem>{error}</Problem>}
        {info && (
          <div className="flex flex-wrap items-center gap-2">
            <Badge>{rom.describe(info.kind)}</Badge>
            <Badge variant="secondary">{rom.size(info.size)}</Badge>
            {info.packed && (
              <Badge variant="secondary">
                {info.packed}, {rom.size(info.packedSize)} compressed
              </Badge>
            )}
            {path && (
              <Button variant="outline" onClick={download} disabled={saving === "Reading…"}>
                <Download /> {info.packed ? "Save decompressed" : "Save file"}
              </Button>
            )}
            {saving && <span className="text-sm text-muted-foreground">{saving}</span>}
          </div>
        )}
        {info?.problem && <Problem>Not all of this file could be read: {info.problem}.</Problem>}
      </header>
      {info && info.fields.length > 0 && (
        <dl className="grid grid-cols-[minmax(0,auto)_minmax(0,1fr)] gap-x-6 gap-y-2">
          {info.fields.map(([label, value]) => (
            <div key={label} className="contents">
              <dt className="text-muted-foreground">{label}</dt>
              <dd className="whitespace-pre-line [overflow-wrap:anywhere]">{value || "–"}</dd>
            </div>
          ))}
        </dl>
      )}
      {info && info.images.length > 0 && <Picture path={path} info={info} name={name} palettes={palettes} />}
      {info && info.sounds > 0 && <Sounds path={path} count={info.sounds} name={name} />}
      {info?.text && <Messages path={path} />}
      {info && <Hex path={path} size={info.size} />}
    </article>
  )
}
