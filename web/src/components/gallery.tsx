import { useMemo, useState } from "react"
import { Button } from "@/components/ui/button"
import { KindIcon } from "@/components/kind-icon"
import { Pixels } from "@/components/pixels"
import { Steps } from "@/components/steps"
import { useAnswer } from "@/lib/use-answer"
import * as rom from "@/lib/rom"

const PAGE = 60
const NAMES: Record<rom.Family | "all", string> = {
  all: "All",
  archive: "Archives",
  picture: "Pictures",
  sound: "Sounds",
  text: "Text",
  other: "Other",
}

function Thumbnail({ path, look }: { path: string; look: rom.Look }) {
  const { value } = useAnswer(path, () => rom.image(path, 0, look))
  return value ? <Pixels data={value.pixels} label="" className="max-h-full max-w-full min-w-[40%] object-contain" /> : null
}

/** What is in an archive, with a picture of each file that has one. */
export function Gallery({ within, list, onOpen }: { within: string; list: rom.Entry[]; onOpen: (path: string, entry: rom.Entry) => void }) {
  const [only, setOnly] = useState<rom.Family | "all">("all")
  const [page, setPage] = useState(0)
  const counts = useMemo(() => {
    const out = new Map<rom.Family, number>()
    for (const e of list) out.set(rom.family(e.kind), (out.get(rom.family(e.kind)) ?? 0) + 1)
    return out
  }, [list])
  const shown = useMemo(() => (only === "all" ? list : list.filter((e) => rom.family(e.kind) === only)), [list, only])
  const pages = Math.ceil(shown.length / PAGE)
  return (
    <section aria-label="Contents">
      <div className="mb-4 flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap gap-1.5">
          {(["all", "picture", "sound", "text", "archive", "other"] as const)
            .filter((f) => f === "all" || counts.has(f))
            .map((f) => (
              <Button
                key={f}
                variant={only === f ? "default" : "outline"}
                className="h-9 rounded-full px-3.5"
                aria-pressed={only === f}
                onClick={() => {
                  setOnly(f)
                  setPage(0)
                }}
              >
                {NAMES[f]}
                <span className="tabular-nums opacity-70">{(f === "all" ? list.length : counts.get(f)!).toLocaleString()}</span>
              </Button>
            ))}
        </div>
        {pages > 1 && <Steps at={page} count={pages} name="page of files" onChange={setPage} />}
      </div>
      <ul className="grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-3">
        {shown.slice(page * PAGE, (page + 1) * PAGE).map((entry) => {
          const path = rom.join(within, entry.key)
          const picture = rom.family(entry.kind) === "picture" && entry.size > 0
          return (
            <li key={path}>
              <button
                type="button"
                title={entry.name}
                onClick={() => onOpen(path, entry)}
                className="group w-full overflow-hidden rounded-xl border bg-card text-left transition-[border-color,transform] outline-none hover:-translate-y-0.5 hover:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"
              >
                <span className="flex h-28 items-center justify-center overflow-hidden bg-muted p-3">
                  {picture ? (
                    <Thumbnail path={path} look={rom.guess(list, entry, within)} />
                  ) : (
                    <KindIcon kind={entry.kind} className="size-8 opacity-70" />
                  )}
                </span>
                <span className="block p-2.5">
                  <span className="flex items-center gap-1.5 text-sm font-medium">
                    <KindIcon kind={entry.kind} className="size-3.5" />
                    <span className="truncate">{rom.last(entry.name)}</span>
                  </span>
                  <span className="block truncate text-xs text-muted-foreground">
                    {entry.kind && entry.kind !== "data" ? `${entry.kind.toUpperCase()}, ` : ""}
                    {rom.size(entry.size)}
                  </span>
                </span>
              </button>
            </li>
          )
        })}
      </ul>
    </section>
  )
}
