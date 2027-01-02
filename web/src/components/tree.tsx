import { useEffect, useMemo, useRef, useState } from "react"
import { ChevronRight, Folder, Search } from "lucide-react"
import { KindIcon } from "@/components/kind-icon"
import { Input } from "@/components/ui/input"
import { cn } from "@/lib/utils"
import { type Entry, join, size } from "@/lib/rom"

const ROW = 32

interface Row {
  id: string
  label: string
  depth: number
  entry?: Entry
  /** What is inside, in number, for a folder. */
  count?: number
}

interface Group {
  folders: Map<string, Group>
  files: Entry[]
}

function group(entries: Entry[]) {
  const top: Group = { folders: new Map(), files: [] }
  for (const entry of entries) {
    let at = top
    for (const part of entry.name.split("/").slice(0, -1)) {
      let next = at.folders.get(part)
      if (!next) at.folders.set(part, (next = { folders: new Map(), files: [] }))
      at = next
    }
    at.files.push(entry)
  }
  return top
}

interface Props {
  lists: Record<string, Entry[]>
  selected: string
  opened: Set<string>
  /** `path` is that of a file, or none for a folder. */
  onRow: (id: string, entry?: Entry) => void
  onShow: (path: string) => void
}

/** The files of the ROM. Only the rows in sight are drawn, as an archive can hold tens of thousands. */
export function Tree({ lists, selected, opened, onRow, onShow }: Props) {
  const box = useRef<HTMLDivElement>(null)
  const [view, setView] = useState({ top: 0, height: 800 })
  const [filter, setFilter] = useState("")
  const groups = useMemo(() => Object.fromEntries(Object.entries(lists).map(([k, v]) => [k, group(v)])), [lists])

  const rows = useMemo(() => {
    const out: Row[] = []
    const wanted = filter.trim().toLowerCase()
    if (wanted) {
      for (const [path, entries] of Object.entries(lists))
        for (const entry of entries)
          if (entry.name.toLowerCase().includes(wanted) || entry.kind === wanted)
            out.push({ id: join(path, entry.key), label: entry.name, depth: 0, entry })
      return out
    }
    const walk = (at: Group, path: string, folder: string, depth: number) => {
      for (const [name, inside] of at.folders) {
        const id = `${path}|${folder}${name}/`
        out.push({ id, label: name, depth, count: inside.files.length + inside.folders.size })
        if (opened.has(id)) walk(inside, path, `${folder}${name}/`, depth + 1)
      }
      for (const entry of at.files) {
        const id = join(path, entry.key)
        out.push({ id, label: entry.name.split("/").pop()!, depth, entry })
        if (opened.has(id) && groups[id]) walk(groups[id], id, "", depth + 1)
      }
    }
    if (groups[""]) walk(groups[""], "", "", 0)
    return out
  }, [lists, groups, opened, filter])

  useEffect(() => {
    const el = box.current!
    const measure = () => setView({ top: el.scrollTop, height: el.clientHeight })
    const watch = new ResizeObserver(measure)
    watch.observe(el)
    el.addEventListener("scroll", measure, { passive: true })
    return () => {
      watch.disconnect()
      el.removeEventListener("scroll", measure)
    }
  }, [])

  // The file that is shown stays in sight when it is chosen elsewhere.
  const place = rows.findIndex((r) => r.id === selected)
  useEffect(() => {
    const el = box.current!
    if (place < 0) return
    if (place * ROW < el.scrollTop) el.scrollTop = place * ROW
    else if ((place + 1) * ROW > el.scrollTop + el.clientHeight) el.scrollTop = (place + 1) * ROW - el.clientHeight
  }, [place, selected])

  const onKey = (e: React.KeyboardEvent) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    const row = rows[place]
    if (step) {
      // The next file: folders are passed over, and archives are shown without being opened.
      let next = place + step
      while (rows[next] && !rows[next].entry) next += step
      if (rows[next]) onShow(rows[next].id)
    } else if (row && (e.key === "ArrowRight" || e.key === "ArrowLeft") && row.entry?.holds) {
      if (opened.has(row.id) !== (e.key === "ArrowRight")) onRow(row.id, row.entry)
    } else return
    e.preventDefault()
  }

  const first = Math.max(0, Math.floor(view.top / ROW) - 8)
  const shown = rows.slice(first, first + Math.ceil(view.height / ROW) + 16)

  return (
    <nav aria-label="Files" className="flex h-full min-h-0 flex-col">
      <div className="relative p-3">
        <Search aria-hidden className="pointer-events-none absolute top-1/2 left-6 size-4 -translate-y-1/2 text-muted-foreground" />
        <Input
          id="filter"
          type="search"
          className="h-10 rounded-full bg-background pl-9 text-base md:text-sm"
          placeholder="Find in opened files"
          aria-label="Find in opened files"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
        />
      </div>
      <div
        ref={box}
        tabIndex={0}
        role="group"
        aria-label="Files: arrow keys go through them"
        onKeyDown={onKey}
        className="min-h-0 flex-1 overflow-y-auto px-2 pb-3 outline-none focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      >
        {rows.length === 0 && (
          <p className="p-4 text-sm text-muted-foreground">
            {filter ? "No opened file matches. Files inside archives are found once the archive is open." : "No files in here."}
          </p>
        )}
        <div className="relative" style={{ height: rows.length * ROW }}>
          {shown.map((row, i) => {
            const holds = !row.entry || row.entry.holds
            return (
              <button
                key={row.id}
                type="button"
                tabIndex={-1}
                title={row.label}
                aria-expanded={holds && !filter ? opened.has(row.id) : undefined}
                aria-current={row.id === selected || undefined}
                onClick={() => onRow(row.id, row.entry)}
                className={cn(
                  "absolute inset-x-0 flex items-center gap-1.5 rounded-lg pr-2.5 text-left text-sm outline-none hover:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset",
                  row.id === selected && "bg-accent text-accent-foreground hover:bg-accent"
                )}
                style={{ top: (first + i) * ROW, height: ROW, paddingLeft: 8 + Math.min(row.depth, 10) * 14 }}
              >
                <ChevronRight
                  className={cn("size-4 shrink-0 text-muted-foreground", !holds && "invisible", opened.has(row.id) && "rotate-90")}
                />
                {row.entry ? (
                  <KindIcon kind={row.entry.kind} />
                ) : (
                  <Folder aria-hidden className="size-4 shrink-0 fill-current/20 text-muted-foreground" />
                )}
                <span className="min-w-0 flex-1 truncate">{row.label}</span>
                <span className="shrink-0 text-xs tabular-nums text-muted-foreground">{row.entry ? size(row.entry.size) : row.count}</span>
              </button>
            )
          })}
        </div>
      </div>
    </nav>
  )
}
