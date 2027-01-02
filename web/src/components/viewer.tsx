import { useEffect, useRef, useState } from "react"
import { Download, Grid3x3, Maximize, Minus, Plus } from "lucide-react"
import { Button } from "@/components/ui/button"
import { NativeSelect, NativeSelectOption } from "@/components/ui/native-select"
import { Pixels, png } from "@/components/pixels"
import { Steps } from "@/components/steps"
import { useAnswer } from "@/lib/use-answer"
import { cn } from "@/lib/utils"
import * as rom from "@/lib/rom"

/** A file beside this one that gives it colours or tiles. */
export interface Choice {
  path: string
  name: string
}

interface Props {
  path: string
  name: string
  info: rom.Info
  palettes: Choice[]
  tiles: Choice[]
}

function Choose({
  id,
  label,
  value,
  none,
  choices,
  onChange,
}: {
  id: string
  label: string
  value: string
  none: string
  choices: Choice[]
  onChange: (v: string) => void
}) {
  return (
    <label className="grid gap-1.5 text-sm">
      <span className="text-muted-foreground">{label}</span>
      <NativeSelect id={id} className="w-full" value={value} onChange={(e) => onChange(e.target.value)}>
        <NativeSelectOption value="">{none}</NativeSelectOption>
        {choices.map((c) => (
          <NativeSelectOption key={c.path} value={c.path}>
            {c.name}
          </NativeSelectOption>
        ))}
      </NativeSelect>
    </label>
  )
}

/** Shows the pictures of a file, with the files that it takes its colours and tiles from. */
export function Viewer({ path, name, info, palettes, tiles }: Props) {
  const [index, setIndex] = useState(0)
  const [look, setLook] = useState<Required<rom.Look>>({
    palette: palettes[0]?.path ?? "",
    tiles: tiles[0]?.path ?? "",
    layout: "",
    bank: 0,
  })
  const [zoom, setZoom] = useState(0)
  const [grid, setGrid] = useState(false)
  const stage = useRef<HTMLDivElement>(null)
  const [room, setRoom] = useState(600)
  const { value, error } = useAnswer(`${path}:${index}:${JSON.stringify(look)}`, () => rom.image(path, index, look))

  useEffect(() => {
    const watch = new ResizeObserver(([entry]) => setRoom(entry.contentRect.width))
    watch.observe(stage.current!)
    return () => watch.disconnect()
  }, [])

  const data = value?.pixels
  // As large as fits, in whole pixels.
  const fit = data ? Math.max(1, Math.min(16, Math.floor((room - 32) / data.width), Math.floor(448 / data.height))) : 1
  const scale = zoom || fit
  const needsColors = ["ncgr", "ncer", "nscr"].includes(info.kind)
  const needsTiles = ["ncer", "nscr"].includes(info.kind)
  const set = (change: Partial<rom.Look>) => setLook((old) => ({ ...old, ...change }))

  return (
    <div className={cn("grid gap-5", needsColors && "xl:grid-cols-[minmax(0,1fr)_16rem]")}>
      <div className="min-w-0 overflow-hidden rounded-xl border bg-card">
        <div className="flex flex-wrap items-center justify-between gap-1 border-b px-2 py-1.5">
          <div className="flex items-center">
            <Button variant="ghost" size="icon-lg" aria-label="Zoom out" disabled={scale <= 1} onClick={() => setZoom(scale - 1)}>
              <Minus />
            </Button>
            <span className="w-10 text-center text-sm tabular-nums">{scale}×</span>
            <Button variant="ghost" size="icon-lg" aria-label="Zoom in" disabled={scale >= 24} onClick={() => setZoom(scale + 1)}>
              <Plus />
            </Button>
            <Button variant="ghost" size="icon-lg" aria-label="Fit" title="Fit" disabled={!zoom} onClick={() => setZoom(0)}>
              <Maximize />
            </Button>
            <Button
              variant="ghost"
              size="icon-lg"
              aria-label="Show the edges of tiles"
              title="Show the edges of tiles"
              aria-pressed={grid}
              className="aria-pressed:bg-accent aria-pressed:text-accent-foreground"
              onClick={() => setGrid(!grid)}
            >
              <Grid3x3 />
            </Button>
          </div>
          {info.images.length > 1 && <Steps at={index} count={info.images.length} name="picture" onChange={setIndex} />}
          <Button
            variant="ghost"
            className="h-9"
            disabled={!data}
            onClick={async () => rom.save(await png(data!), `${rom.last(name)}-${index}.png`)}
          >
            <Download /> PNG
          </Button>
        </div>
        <div ref={stage} className="min-h-56 overflow-auto">
          {error ? (
            <p className="p-6 text-sm text-destructive">{error}</p>
          ) : (
            data && (
              <div className="flex min-h-56 w-fit min-w-full items-center justify-center p-4">
                <div className="checks relative">
                  <Pixels data={data} scale={scale} label={info.images[index]} />
                  {grid && (
                    <span
                      aria-hidden
                      className="absolute inset-0"
                      style={{
                        backgroundImage:
                          "linear-gradient(to right, #e5202a 1px, transparent 1px), linear-gradient(#e5202a 1px, transparent 1px)",
                        backgroundSize: `${8 * scale}px ${8 * scale}px`,
                        opacity: 0.7,
                      }}
                    />
                  )}
                </div>
              </div>
            )
          )}
        </div>
        <p className="border-t px-4 py-2 text-sm text-muted-foreground">
          {info.images[index]}
          {data && `, ${data.width} × ${data.height} pixels`}
        </p>
      </div>
      {needsColors && (
        <div className="grid content-start gap-4 sm:grid-cols-2 xl:grid-cols-1">
          {needsTiles && (
            <Choose id="tiles" label="Tiles from" value={look.tiles} none="None" choices={tiles} onChange={(v) => set({ tiles: v })} />
          )}
          <Choose
            id="palette"
            label="Colours from"
            value={look.palette}
            none="None (greys)"
            choices={palettes}
            onChange={(v) => set({ palette: v })}
          />
          <label className="grid gap-1.5 text-sm">
            <span className="text-muted-foreground">Set of 16 colours</span>
            <NativeSelect id="bank" className="w-full" value={look.bank} onChange={(e) => set({ bank: Number(e.target.value) })}>
              {Array.from({ length: 16 }, (_, i) => (
                <NativeSelectOption key={i} value={i}>
                  {i + 1}
                </NativeSelectOption>
              ))}
            </NativeSelect>
          </label>
          {info.kind === "ncgr" && (
            <label className="grid gap-1.5 text-sm">
              <span className="text-muted-foreground">Order of the tiles</span>
              <NativeSelect
                id="layout"
                className="w-full"
                value={look.layout}
                onChange={(e) => set({ layout: e.target.value as rom.Look["layout"] })}
              >
                <NativeSelectOption value="">{`Automatic${value && !look.layout ? (value.sprite ? " (sprite)" : " (rows)") : ""}`}</NativeSelectOption>
                <NativeSelectOption value="sprite">Sprite</NativeSelectOption>
                <NativeSelectOption value="rows">Rows</NativeSelectOption>
              </NativeSelect>
            </label>
          )}
        </div>
      )}
    </div>
  )
}
