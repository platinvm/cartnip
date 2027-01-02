// What the page asks of cartnip, which runs in a worker.

export interface Entry {
  key: string
  name: string
  size: number
  kind: string
  packed: string
  holds: boolean
}

export interface Info {
  kind: string
  holds: boolean
  size: number
  packed: string
  packedSize: number
  fields: [string, string][]
  images: string[]
  sounds: number
  text: boolean
  problem: string | null
}

const worker = new Worker(new URL("../rom.worker.ts", import.meta.url), { type: "module" })
const waiting = new Map<number, { resolve: (out: ArrayBuffer) => void; reject: (e: Error) => void }>()
let asked = 0

worker.onmessage = ({ data }) => {
  const call = waiting.get(data.id)
  waiting.delete(data.id)
  if (data.error) call?.reject(new Error(data.error))
  else call?.resolve(data.out)
}

function send(message: { file: File } | { request: string }) {
  return new Promise<ArrayBuffer>((resolve, reject) => {
    waiting.set(++asked, { resolve, reject })
    worker.postMessage({ id: asked, ...message })
  })
}

const ask = (...words: (string | number)[]) => send({ request: words.join("\n") })
const json = async <T>(answer: Promise<ArrayBuffer>) => JSON.parse(new TextDecoder().decode(await answer)) as T

export const open = (file: File) => send({ file })
export const list = (path: string) => json<Entry[]>(ask("list", path))
export const info = (path: string) => json<Info>(ask("info", path))
export const text = (path: string) => json<[string, string][]>(ask("text", path))
export const bytes = (path: string, offset: number, len: number) => ask("bytes", path, offset, len)

/** How to show a picture, for those that need more than their own file. */
export interface Look {
  /** The path of a palette, and of the tiles for what only says where they go. */
  palette?: string
  tiles?: string
  layout?: "" | "rows" | "sprite"
  /** Which 16 colours of the palette. */
  bank?: number
}

export interface Picture {
  pixels: ImageData
  /** Whether the tiles were put in the order of a sprite. */
  sprite: boolean
}

export async function image(path: string, index: number, look: Look = {}): Promise<Picture> {
  const out = await ask("image", path, index, look.palette ?? "", look.tiles ?? "", look.layout ?? "", look.bank ?? 0)
  const [width, height, sprite] = new Uint32Array(out, 0, 3)
  return { pixels: new ImageData(new Uint8ClampedArray(out, 12), width, height), sprite: sprite === 1 }
}

/** A sound as a WAV file. */
export async function sound(path: string, index: number) {
  const out = await ask("audio", path, index)
  const [rate, channels] = new Uint32Array(out, 0, 2)
  const samples = new Int16Array(out, 8)
  const each = samples.length / channels
  const mixed = new Int16Array(samples.length)
  for (let c = 0; c < channels; c++) for (let i = 0; i < each; i++) mixed[i * channels + c] = samples[c * each + i]
  const head = new DataView(new ArrayBuffer(44))
  const word = (at: number, s: string) => [...s].forEach((c, i) => head.setUint8(at + i, c.charCodeAt(0)))
  word(0, "RIFF")
  head.setUint32(4, 36 + mixed.byteLength, true)
  word(8, "WAVEfmt ")
  head.setUint32(16, 16, true)
  head.setUint16(20, 1, true)
  head.setUint16(22, channels, true)
  head.setUint32(24, rate, true)
  head.setUint32(28, rate * channels * 2, true)
  head.setUint16(32, channels * 2, true)
  head.setUint16(34, 16, true)
  word(36, "data")
  head.setUint32(40, mixed.byteLength, true)
  return new Blob([head, mixed], { type: "audio/wav" })
}

/** A whole file, read in pieces so that a large one does not fill the memory of the worker. */
export async function whole(path: string, size: number) {
  const pieces: ArrayBuffer[] = []
  for (let at = 0; at < size; at += 16 << 20) pieces.push(await bytes(path, at, 16 << 20))
  return new Blob(pieces)
}

export function save(blob: Blob, name: string) {
  const link = document.createElement("a")
  link.href = URL.createObjectURL(blob)
  link.download = name.split("/").pop() || "file"
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
}

export function size(n: number) {
  if (n < 1024) return `${n} B`
  const unit = n < 1 << 20 ? "KiB" : n < 1 << 30 ? "MiB" : "GiB"
  const value = n / (unit === "KiB" ? 1 << 10 : unit === "MiB" ? 1 << 20 : 1 << 30)
  return `${value.toFixed(value < 10 ? 1 : 0)} ${unit}`
}

export type Family = "archive" | "picture" | "sound" | "text" | "other"
const FAMILIES: Record<Exclude<Family, "other">, string[]> = {
  archive: ["nds", "gba", "ncsd", "ncch", "cia", "exefs", "romfs", "narc", "garc", "darc", "sarc", "sdat"],
  picture: ["ncgr", "nclr", "ncer", "nscr", "bclim", "nsbtx", "smdh"],
  sound: ["swar", "strm", "sseq", "ssar", "sbnk", "bcwav", "bcstm"],
  text: ["msbt"],
}
export const family = (kind: string) =>
  (Object.keys(FAMILIES) as Exclude<Family, "other">[]).find((f) => FAMILIES[f].includes(kind)) ?? "other"

export const join = (path: string, key: string) => (path ? `${path}/${key}` : key)
export const parent = (path: string) => path.split("/").slice(0, -1).join("/")
export const last = (path: string) => path.split("/").pop()!

const stem = (name: string) => name.split("/").pop()!.split(".")[0]

/**
 * The files of a kind in a list, the likeliest to go with one of them first. That is the one of the same name, or else
 * the next one in the direction in which they come: an archive has them either before or after what they are for.
 */
export function partners(list: Entry[], entry: Entry, kind: string) {
  const here = list.indexOf(entry)
  const all = list.map((e, at) => ({ e, at })).filter(({ e }) => e.kind === kind)
  if (!all.length) return []
  const after = list.findIndex((e) => e.kind === entry.kind) < all[0].at
  const numbered = /^\d+$/.test(stem(entry.name))
  const far = ({ e, at }: { e: Entry; at: number }) => {
    if (!numbered && stem(e.name) === stem(entry.name)) return -1
    return Math.abs(at - here) + (at > here === after ? 0 : list.length)
  }
  return all.sort((a, b) => far(a) - far(b)).map(({ e }) => e)
}

/** What a picture needs from the files beside it, as well as can be told. */
export function guess(list: Entry[], entry: Entry, within: string): Look {
  const first = (kind: string) => {
    const [found] = partners(list, entry, kind)
    return found && join(within, found.key)
  }
  if (entry.kind === "ncgr") return { palette: first("nclr") }
  if (entry.kind === "ncer" || entry.kind === "nscr") return { palette: first("nclr"), tiles: first("ncgr") }
  return {}
}

const KINDS: Record<string, string> = {
  nds: "Nintendo DS ROM",
  gba: "Game Boy Advance ROM",
  gb: "Game Boy ROM",
  ncsd: "Nintendo 3DS ROM",
  ncch: "3DS partition",
  cia: "3DS installable title",
  exefs: "3DS program files",
  romfs: "3DS game files",
  narc: "archive (NARC)",
  garc: "archive (GARC)",
  darc: "archive (DARC)",
  sarc: "archive (SARC)",
  sdat: "sound archive (SDAT)",
  swar: "sound samples (SWAR)",
  strm: "streamed sound (STRM)",
  sseq: "music (SSEQ)",
  ssar: "sound effects (SSAR)",
  sbnk: "instruments (SBNK)",
  ncgr: "tiles (NCGR)",
  nclr: "palette (NCLR)",
  nscr: "tile map (NSCR)",
  ncer: "sprite (NCER)",
  nanr: "sprite animation (NANR)",
  nftr: "font (NFTR)",
  nsbmd: "3D model (NSBMD)",
  nsbtx: "textures (NSBTX)",
  nsbca: "3D animation (NSBCA)",
  smdh: "icon and titles (SMDH)",
  bclim: "image (BCLIM)",
  msbt: "messages (MSBT)",
  bclyt: "layout (BCLYT)",
  bclan: "layout animation (BCLAN)",
  bcfnt: "font (BCFNT)",
  bcwav: "sound (BCWAV)",
  bcstm: "streamed sound (BCSTM)",
  cgfx: "3D graphics (CGFX)",
  bch: "3D graphics (BCH)",
  cbmd: "banner (CBMD)",
  data: "unrecognized data",
  "": "not checked yet",
}
export const describe = (kind: string) => KINDS[kind] ?? kind.toUpperCase()
