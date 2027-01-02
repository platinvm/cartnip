import { AudioLines, File, Image, MessageSquareText, Package, Palette } from "lucide-react"
import { cn } from "@/lib/utils"
import { family } from "@/lib/rom"

const ICONS = { archive: Package, picture: Image, sound: AudioLines, text: MessageSquareText, other: File }
const COLORS = {
  archive: "text-[#b7791f] dark:text-[#f0bd4f]",
  picture: "text-[#2f7d4a] dark:text-[#8fd6a0]",
  sound: "text-[#7c4dbe] dark:text-[#c3a6f2]",
  text: "text-[#2468b4] dark:text-[#8cbdf2]",
  other: "text-muted-foreground",
}

export function KindIcon({ kind, className }: { kind: string; className?: string }) {
  const group = family(kind)
  const Icon = kind === "nclr" ? Palette : ICONS[group]
  return <Icon aria-hidden className={cn("size-4 shrink-0", COLORS[group], className)} />
}
