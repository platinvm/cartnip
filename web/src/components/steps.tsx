import { ChevronLeft, ChevronRight } from "lucide-react"
import { Button } from "@/components/ui/button"

/** Arrows to go through a number of things. */
export function Steps({ at, count, name, onChange }: { at: number; count: number; name: string; onChange: (at: number) => void }) {
  return (
    <div className="flex items-center">
      <Button variant="ghost" size="icon-lg" aria-label={`Previous ${name}`} disabled={at === 0} onClick={() => onChange(at - 1)}>
        <ChevronLeft />
      </Button>
      <span className="min-w-16 text-center text-sm tabular-nums text-muted-foreground">
        {(at + 1).toLocaleString()} / {count.toLocaleString()}
      </span>
      <Button variant="ghost" size="icon-lg" aria-label={`Next ${name}`} disabled={at + 1 >= count} onClick={() => onChange(at + 1)}>
        <ChevronRight />
      </Button>
    </div>
  )
}
