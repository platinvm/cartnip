import { type ReactNode, useEffect, useState } from "react"
import { Download, FolderArchive, Play } from "lucide-react"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs"
import { Gallery } from "@/components/gallery"
import { KindIcon } from "@/components/kind-icon"
import { Pixels } from "@/components/pixels"
import { Steps } from "@/components/steps"
import { type Choice, Viewer } from "@/components/viewer"
import { useAnswer } from "@/lib/use-answer"
import * as rom from "@/lib/rom"
import { MOST_FILES, Zip } from "@/lib/zip"

function Problem({ children }: { children: ReactNode }) {
  return <p className="text-sm text-destructive">{children}</p>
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
    <section aria-label="Sounds">
      <div className="mb-3 flex justify-end">{pages > 1 && <Steps at={page} count={pages} name="page of sounds" onChange={setPage} />}</div>
      <div className="flex flex-wrap gap-2">
        {Array.from({ length: Math.min(60, count - first) }, (_, i) => first + i).map((i) => (
          <Button
            key={i}
            variant={playing?.index === i ? "default" : "secondary"}
            className="h-10 min-w-16 tabular-nums"
            onClick={() => play(i)}
          >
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
    </section>
  )
}

function Messages({ path }: { path: string }) {
  const { value, error } = useAnswer(path, () => rom.text(path))
  return (
    <section aria-label="Messages" className="rounded-xl border bg-card p-5">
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
    </section>
  )
}

const PAGE = 512

function Hex({ path, size }: { path: string; size: number }) {
  const [page, setPage] = useState(0)
  const { value, error } = useAnswer(`${path}:${page}`, () => rom.bytes(path, page * PAGE, PAGE))
  const data = value && new Uint8Array(value)
  const lines = []
  for (let at = 0; data && at < data.length; at += 16) {
    const row = [...data.subarray(at, at + 16)]
    lines.push({
      at: (page * PAGE + at).toString(16).padStart(8, "0"),
      hex: row
        .map((b) => b.toString(16).padStart(2, "0"))
        .join(" ")
        .padEnd(47),
      text: row.map((b) => (b >= 32 && b < 127 ? String.fromCharCode(b) : ".")).join(""),
    })
  }
  const pages = Math.max(1, Math.ceil(size / PAGE))
  return (
    <section aria-label="Bytes" className="overflow-hidden rounded-xl border bg-card">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b px-3 py-1.5">
        <form
          className="flex items-center gap-2 text-sm"
          onSubmit={(e) => {
            e.preventDefault()
            const offset = parseInt(String(new FormData(e.currentTarget).get("offset")), 16)
            if (offset >= 0) setPage(Math.min(pages - 1, Math.floor(offset / PAGE)))
          }}
        >
          <label htmlFor="offset" className="text-muted-foreground">
            Go to
          </label>
          <Input id="offset" name="offset" className="h-9 w-28 font-mono" placeholder="0x1F00" autoComplete="off" />
        </form>
        {pages > 1 && <Steps at={page} count={pages} name="page of bytes" onChange={setPage} />}
      </div>
      {error && <Problem>{error}</Problem>}
      {size === 0 && <p className="p-4 text-sm text-muted-foreground">This file is empty.</p>}
      <pre className="overflow-x-auto p-4 font-mono text-[13px] leading-5">
        {lines.map((l) => (
          <div key={l.at}>
            <span className="text-muted-foreground select-none">{l.at}</span>
            {"  "}
            {l.hex}
            {"  "}
            <span className="text-[#2f7d4a] dark:text-[#8fd6a0]">{l.text}</span>
          </div>
        ))}
      </pre>
    </section>
  )
}

/** The most that is put in one ZIP file, as all of it is in memory. */
const LARGEST_ZIP = 1 << 30

interface Props {
  path: string
  name: string
  entry?: rom.Entry
  /** The files beside it, and those inside it once they are known. */
  around: rom.Entry[]
  inside?: rom.Entry[]
  onOpen: (path: string, entry: rom.Entry) => void
  /** Called with what the file turned out to be. */
  onInfo: (path: string, info: rom.Info) => void
}

export function Details({ path, name, entry, around, inside, onOpen, onInfo }: Props) {
  const { value: info, error } = useAnswer(`info:${path}`, () => rom.info(path))
  const [saving, setSaving] = useState("")
  const [failed, setFailed] = useState("")
  useEffect(() => {
    if (info) onInfo(path, info)
  }, [path, info, onInfo])

  const beside = (kind: string): Choice[] =>
    entry
      ? rom
          .partners(around, entry, kind)
          .slice(0, 200)
          .map((e) => ({ path: rom.join(rom.parent(path), e.key), name: e.name }))
      : []

  const run = async (work: () => Promise<void>) => {
    setFailed("")
    setSaving("Reading…")
    try {
      await work()
    } catch (e) {
      setFailed((e as Error).message)
    }
    setSaving("")
  }
  const download = () => run(async () => rom.save(await rom.whole(path, info!.size), name))
  const downloadAll = () =>
    run(async () => {
      if (inside!.length > MOST_FILES) throw new Error("These are too many files for one ZIP file.")
      const zip = new Zip()
      let total = 0
      for (const [i, file] of inside!.entries()) {
        const at = rom.join(path, file.key)
        const { size } = await rom.info(at)
        total += size
        if (total > LARGEST_ZIP) throw new Error("This is more than 1 GiB. Open a smaller archive inside, and save that.")
        zip.add(file.name, await (await rom.whole(at, size)).arrayBuffer())
        if (i % 20 === 0) setSaving(`${i + 1} of ${inside!.length}`)
      }
      rom.save(zip.finish(), `${rom.last(name)}.zip`)
    })

  const fields = info?.fields.filter(([, value]) => value.trim()) ?? []

  // The icon of a game goes beside its name.
  const icon = info && ["nds", "ncsd", "ncch", "smdh"].includes(info.kind) && info.images.length > 0
  const { value: cover } = useAnswer(icon ? `icon:${path}` : "", async () => (icon ? rom.image(path, 0) : undefined))
  const pictures = info && !icon && info.images.length > 0
  const views = info
    ? [
        inside?.length && { id: "contents", label: "Contents" },
        pictures && { id: "picture", label: info.images.length > 1 ? "Pictures" : "Picture" },
        info.sounds > 0 && { id: "sounds", label: "Sounds" },
        info.text && { id: "messages", label: "Messages" },
        { id: "bytes", label: "Bytes" },
      ].filter((v) => !!v)
    : []

  return (
    <article className="mx-auto max-w-6xl space-y-6 p-4 md:p-8">
      <header className="flex flex-wrap items-start gap-4">
        {cover ? (
          <Pixels data={cover.pixels} label="Icon" className="size-16 rounded-xl border bg-card" />
        ) : (
          <span className="grid size-16 place-items-center rounded-xl border bg-card">
            <KindIcon kind={info?.kind ?? entry?.kind ?? ""} className="size-7" />
          </span>
        )}
        <div className="min-w-0 flex-1 basis-60">
          <h1 className="font-heading text-2xl leading-tight [overflow-wrap:anywhere] md:text-3xl">{rom.last(name)}</h1>
          {info && (
            <p className="mt-1 text-sm text-muted-foreground">
              {rom.describe(info.kind)}, {rom.size(info.size)}
              {info.packed && ` (${rom.size(info.packedSize)} compressed with ${info.packed})`}
            </p>
          )}
        </div>
        {info && (
          <div className="flex flex-wrap items-center gap-2">
            {path && (
              <Button variant="outline" className="h-10 px-3.5" onClick={download} disabled={!!saving}>
                <Download /> Save
              </Button>
            )}
            {path && inside && inside.length > 0 && (
              <Button variant="outline" className="h-10 px-3.5" onClick={downloadAll} disabled={!!saving}>
                <FolderArchive /> Save all as ZIP
              </Button>
            )}
            <span role="status" className="text-sm tabular-nums text-muted-foreground">
              {saving}
            </span>
          </div>
        )}
      </header>
      {(error || failed) && <Problem>{error || failed}</Problem>}
      {info?.problem && <Problem>Not all of this file could be read: {info.problem}.</Problem>}
      {fields.length > 0 && (
        <dl
          className={
            fields.length < 4
              ? "flex flex-wrap gap-x-10 gap-y-3"
              : "grid grid-cols-2 gap-x-6 gap-y-4 rounded-xl border bg-card p-5 sm:grid-cols-3 lg:grid-cols-4"
          }
        >
          {fields.map(([label, value]) => (
            <div key={label}>
              <dt className="text-sm text-muted-foreground">{label}</dt>
              <dd className="whitespace-pre-line [overflow-wrap:anywhere]">{value}</dd>
            </div>
          ))}
        </dl>
      )}
      {info && (
        <Tabs key={views[0].id} defaultValue={views[0].id} className="gap-5">
          <TabsList className="h-10! max-w-full overflow-x-auto">
            {views.map((v) => (
              <TabsTrigger key={v.id} value={v.id} className="px-4">
                {v.label}
              </TabsTrigger>
            ))}
          </TabsList>
          <TabsContent value="contents">{inside && <Gallery within={path} list={inside} onOpen={onOpen} />}</TabsContent>
          <TabsContent value="picture">
            {pictures && <Viewer path={path} name={name} info={info} palettes={beside("nclr")} tiles={beside("ncgr")} />}
          </TabsContent>
          <TabsContent value="sounds">
            <Sounds path={path} count={info.sounds} name={rom.last(name)} />
          </TabsContent>
          <TabsContent value="messages">{info.text && <Messages path={path} />}</TabsContent>
          <TabsContent value="bytes">
            <Hex path={path} size={info.size} />
          </TabsContent>
        </Tabs>
      )}
    </article>
  )
}
