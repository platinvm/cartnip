import { useRef } from "react"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/utils"
import cartridge from "../../../brand/cartridge.svg"
import wordmark from "../../../brand/wordmark.svg"

interface Props {
  onFile: (file: File) => void
  onSample: () => void
  error: string
  busy: string
  /** Whether a file is being dragged over the page. */
  over: boolean
  inserted: boolean
}

/** The first screen: a console, whose cartridge goes in when a game is opened. */
export function Landing({ onFile, onSample, error, busy, over, inserted }: Props) {
  const input = useRef<HTMLInputElement>(null)
  return (
    <main
      aria-busy={inserted}
      className={cn("flex min-h-full flex-col overflow-hidden bg-[#a5dbad] text-[#1d1a26]", over && "ring-8 ring-[#c9161f] ring-inset")}
    >
      <div className="relative flex flex-1 flex-col">
        {/* The top of the console, seen from above. */}
        <span aria-hidden className="absolute inset-x-0 bottom-0 h-9 bg-[#f0eef5] sm:h-12" />
        <div className="mx-auto grid w-full max-w-6xl flex-1 gap-8 px-5 pt-8 md:grid-cols-2 md:gap-14 md:pt-16">
          <div className="min-w-0 space-y-5 self-center md:pb-28">
            <img src={wordmark} alt="cartnip" className="-ml-2 w-64 md:w-full md:max-w-md" />
            <h1 className="max-w-md text-lg leading-snug md:text-xl">
              Look inside your Game Boy, GBA, DS and 3DS games: files, pictures, palettes, sounds and text.
            </h1>
            <div className="flex flex-wrap gap-3">
              <Button className="h-12 px-6 text-base" disabled={inserted} onClick={() => input.current!.click()}>
                Open a ROM
              </Button>
              <Button
                variant="ghost"
                className="h-12 border-[#1d1a26] px-5 text-base hover:bg-white/50 hover:text-[#1d1a26]"
                disabled={inserted}
                onClick={onSample}
              >
                Try a sample
              </Button>
              <input
                ref={input}
                id="rom"
                type="file"
                className="hidden"
                aria-label="ROM file"
                onChange={(e) => {
                  if (e.target.files?.[0]) onFile(e.target.files[0])
                  e.target.value = ""
                }}
              />
            </div>
            <p className="max-w-md">
              You can also drop a file anywhere. It is read on this device and never uploaded. 3DS games have to be decrypted.
            </p>
            <p role="status" className="sr-only">
              {busy}
            </p>
            {error && (
              <p role="alert" className="max-w-md rounded-md bg-white p-3 text-[#a10f17]">
                {error}
              </p>
            )}
          </div>
          <div className="relative flex justify-center self-end pb-10 sm:pb-16">
            {/* The slot. */}
            <span
              aria-hidden
              className="absolute bottom-0 h-5 w-[calc(var(--w)*1.16)] border-x-8 border-t-8 border-[#bdb8ca] bg-[#1d1a26] [--w:clamp(132px,38vw,198px)] sm:h-8 md:[--w:330px]"
            />
            <img
              src={cartridge}
              alt=""
              data-state={inserted ? "in" : "out"}
              className="cartridge pixelated relative w-[clamp(132px,38vw,198px)] md:w-[330px]"
            />
          </div>
        </div>
      </div>
      {/* The front of the console, which hides what is in the slot. */}
      <div aria-hidden className="relative z-10 h-24 border-t-8 border-[#bdb8ca] bg-[#d5d1de] sm:h-36">
        <div className="mx-auto flex h-full max-w-6xl items-center justify-between px-5">
          <span className={cn("size-4 border-4 border-[#8d879d] bg-[#4a0810] box-content", inserted && "bg-[#ff3b45] transition-colors delay-700 duration-0")} />
          <span className="flex gap-2">
            {Array.from({ length: 6 }, (_, i) => (
              <i key={i} className="h-10 w-2 bg-[#8d879d] sm:h-14" />
            ))}
          </span>
        </div>
      </div>
    </main>
  )
}
