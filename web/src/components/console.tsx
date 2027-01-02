import type { ReactNode } from "react"
import { cn } from "@/lib/utils"

/** What is shown of a game, which comes up as the screen of a console and then fills the window. */
export function Console({ entering, onEntered, children }: { entering: boolean; onEntered: () => void; children: ReactNode }) {
  return (
    <div
      className={cn("h-full", entering && "console-in pointer-events-none fixed inset-0 z-20")}
      onAnimationEnd={(e) => e.target === e.currentTarget && onEntered()}
    >
      {entering && (
        <div aria-hidden className="absolute -inset-1/3 -z-10 bg-[#d5d1de]">
          {/* The frame of the screen: a fifth of the body is free on each of its sides. */}
          <span className="absolute inset-[17%] rounded-[2vmin] bg-[#1d1a26]" />
          <span className="absolute top-1/2 left-[8.5%] size-[clamp(56px,11vw,190px)] -translate-1/2">
            <i className="absolute inset-x-0 top-1/3 h-1/3 bg-[#1d1a26]" />
            <i className="absolute inset-y-0 left-1/3 w-1/3 bg-[#1d1a26]" />
          </span>
          <span className="absolute top-1/2 left-[91.5%] size-[clamp(56px,11vw,190px)] -translate-1/2">
            <i className="absolute top-0 right-0 size-[46%] rounded-full bg-[#c9161f]" />
            <i className="absolute bottom-0 left-0 size-[46%] rounded-full bg-[#c9161f]" />
          </span>
        </div>
      )}
      {children}
      {entering && <span aria-hidden className="screen-on absolute inset-0 bg-[#0e0d13]" />}
    </div>
  )
}
