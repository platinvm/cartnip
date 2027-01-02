// Runs cartnip away from the page, so that the page never freezes. The ROM stays a File: only the pieces
// that are asked for are read.
import wasmUrl from "./cartnip.wasm?url"

interface Exports {
  memory: WebAssembly.Memory
  open(size: number): void
  request(len: number): number
  run(): number
  answer_at(): number
  answer_len(): number
}

const reader = new (self as unknown as { FileReaderSync: new () => { readAsArrayBuffer(b: Blob): ArrayBuffer } }).FileReaderSync()
const module = fetch(wasmUrl).then(async (r) => WebAssembly.compile(await r.arrayBuffer()))
let file: File | undefined
let wasm: Exports | undefined

async function start() {
  const instance = await WebAssembly.instantiate(await module, {
    page: {
      read(offset: number, to: number, len: number) {
        try {
          const bytes = new Uint8Array(reader.readAsArrayBuffer(file!.slice(offset, offset + len)))
          if (bytes.length !== len) return 0
          new Uint8Array(wasm!.memory.buffer, to, len).set(bytes)
          return 1
        } catch {
          return 0
        }
      },
    },
  })
  wasm = instance.exports as unknown as Exports
  wasm.open(file!.size)
}

async function answer(request: string) {
  if (!wasm) await start()
  const { memory, request: place, run, answer_at, answer_len } = wasm!
  const bytes = new TextEncoder().encode(request)
  const at = place(bytes.length)
  new Uint8Array(memory.buffer, at, bytes.length).set(bytes)
  const ok = run() === 1
  const start_ = answer_at()
  const out = memory.buffer.slice(start_, start_ + answer_len()) as ArrayBuffer
  if (!ok) throw new Error(new TextDecoder().decode(out))
  return out
}

let queue = Promise.resolve()
self.onmessage = ({ data }: MessageEvent<{ id: number; file?: File; request?: string }>) => {
  queue = queue.then(async () => {
    try {
      if (data.file) {
        file = data.file
        wasm = undefined
        await start()
        self.postMessage({ id: data.id })
      } else {
        const out = await answer(data.request!)
        self.postMessage({ id: data.id, out }, { transfer: [out] })
      }
    } catch (e) {
      // After a trap nothing in the memory can be trusted: the next request starts afresh.
      if (e instanceof WebAssembly.RuntimeError) wasm = undefined
      const message = e instanceof WebAssembly.RuntimeError ? "cartnip stopped on this file" : (e as Error).message
      self.postMessage({ id: data.id, error: message })
    }
  })
}
