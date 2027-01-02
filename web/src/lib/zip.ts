// A ZIP file without compression, which is all that saving a folder needs.

const TABLE = Uint32Array.from({ length: 256 }, (_, n) => {
  for (let i = 0; i < 8; i++) n = n & 1 ? (n >>> 1) ^ 0xedb88320 : n >>> 1
  return n
})

function crc32(data: Uint8Array) {
  let crc = ~0
  for (const byte of data) crc = TABLE[(crc ^ byte) & 255] ^ (crc >>> 8)
  return ~crc >>> 0
}

/** Numbers of 16 bits, and of 32 for those given as a list. */
function fields(...values: (number | [number])[]) {
  const out = new DataView(new ArrayBuffer(values.reduce<number>((n, v) => n + (typeof v === "number" ? 2 : 4), 0)))
  let at = 0
  for (const v of values) {
    if (typeof v === "number") out.setUint16(at, v, true)
    else out.setUint32(at, v[0], true)
    at += typeof v === "number" ? 2 : 4
  }
  return out
}

/** The most that a file without the 64-bit extension can have. */
export const MOST_FILES = 65535

export class Zip {
  private body: BlobPart[] = []
  private index: BlobPart[] = []
  private names = new Set<string>()
  private at = 0
  private indexSize = 0

  add(name: string, data: ArrayBuffer) {
    // Names come from the ROM: none may lead out of the folder, and none may be there twice.
    const parts = name.split(/[\\/]/).map((part) => [...part].map((c) => (c < " " || ':*?"<>|'.includes(c) ? "_" : c)).join(""))
    let safe = parts.filter((part) => part && part !== "." && part !== "..").join("/") || "file"
    const wanted = safe
    for (let n = 2; this.names.has(safe.toLowerCase()); n++) safe = `${wanted} (${n})`
    this.names.add(safe.toLowerCase())
    const label = new TextEncoder().encode(safe)
    const crc = crc32(new Uint8Array(data))
    // The flag says that the name is UTF-8, and the date is the first that there is.
    const shared = [20, 0x800, 0, 0, 0x21, [crc], [data.byteLength], [data.byteLength], label.length, 0] as (number | [number])[]
    const head = fields([0x04034b50], ...shared)
    const entry = fields([0x02014b50], 20, ...shared, 0, 0, 0, [0], [this.at])
    this.body.push(head, label, data)
    this.index.push(entry, label)
    this.at += head.byteLength + label.length + data.byteLength
    this.indexSize += entry.byteLength + label.length
  }

  finish() {
    const count = this.index.length / 2
    const end = fields([0x06054b50], 0, 0, count, count, [this.indexSize], [this.at], 0)
    return new Blob([...this.body, ...this.index, end], { type: "application/zip" })
  }
}
