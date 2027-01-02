import { useRef } from "react"
import { Button } from "@/components/ui/button"
import mark from "../../../brand/mark.svg"
import wordmark from "../../../brand/wordmark-dark.svg"

/** The first screen: a game card, as in the logo. */
export function Landing({ onFile, onSample, error, over }: { onFile: (f: File) => void; onSample: () => void; error: string; over: boolean }) {
  const input = useRef<HTMLInputElement>(null)
  return (
    <main className="min-h-full bg-[#1d1a26] p-3 text-white sm:p-6">
      <div className={`relative flex min-h-[calc(100svh-1.5rem)] flex-col rounded-3xl bg-[#c9161f] p-6 sm:min-h-[calc(100svh-3rem)] sm:p-12 ${over ? "ring-8 ring-[#9bd6a3] ring-inset" : ""}`}>
        <span aria-hidden className="absolute top-6 left-6 size-7 rounded-full bg-[#1d1a26]" />
        <span aria-hidden className="absolute right-6 bottom-6 size-7 rounded-full bg-[#1d1a26]" />
        {/* The contacts of the card. */}
        <span aria-hidden className="absolute inset-x-16 bottom-0 flex h-9 justify-between gap-2 rounded-t-lg bg-[#9c1018] px-3 pt-2 sm:inset-x-28 sm:h-14 sm:gap-4 sm:px-5 sm:pt-3">
          {Array.from({ length: 12 }, (_, i) => (
            <i key={i} className="flex-1 rounded-t-sm bg-[#f0bd4f]" />
          ))}
        </span>
        <div className="m-auto grid w-full max-w-6xl items-center gap-8 pt-10 pb-16 md:grid-cols-2 md:gap-14">
          <img src={mark} alt="" className="mx-auto w-full max-w-56 md:max-w-lg" />
          <div className="min-w-0 space-y-6">
            <img src={wordmark} alt="cartnip" className="-ml-2 w-full max-w-md" />
            <h1 className="max-w-md text-xl leading-snug">
              Look inside your Game Boy, GBA, DS and 3DS games: files, pictures, palettes, sounds and text.
            </h1>
            <div className="flex flex-wrap gap-3">
              <Button className="h-12 bg-white px-6 text-base text-[#1d1a26] hover:bg-[#d9efdc]" onClick={() => input.current!.click()}>
                Open a ROM
              </Button>
              <Button variant="ghost" className="h-12 border-white/70 px-5 text-base hover:bg-white/15 hover:text-white" onClick={onSample}>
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
            {error && (
              <p role="alert" className="max-w-md rounded-md bg-white p-3 text-[#a10f17]">
                {error}
              </p>
            )}
          </div>
        </div>
      </div>
    </main>
  )
}
