import { useEffect, useRef } from "react"
import { cn } from "@/lib/utils"

/** A picture on a canvas, each of its pixels `scale` wide. Without a scale it fills its place. */
export function Pixels({ data, scale, label, className }: { data: ImageData; scale?: number; label: string; className?: string }) {
  const canvas = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    canvas.current!.width = data.width
    canvas.current!.height = data.height
    canvas.current!.getContext("2d")!.putImageData(data, 0, 0)
  }, [data])
  return (
    <canvas
      ref={canvas}
      role="img"
      aria-label={label}
      className={cn("pixelated block max-w-none", className)}
      style={scale ? { width: data.width * scale, height: data.height * scale } : undefined}
    />
  )
}

export async function png(data: ImageData) {
  const canvas = new OffscreenCanvas(data.width, data.height)
  canvas.getContext("2d")!.putImageData(data, 0, 0)
  return canvas.convertToBlob({ type: "image/png" })
}
