import path from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

// The page works from any folder of a server, such as GitHub Pages.
export default defineConfig({
  base: "./",
  plugins: [react(), tailwindcss()],
  resolve: { alias: { "@": path.resolve(import.meta.dirname, "src") } },
  // The logo and the sample come from the rest of the repository.
  server: { fs: { allow: [".."] } },
  assetsInclude: ["**/*.nds"],
  worker: { format: "es" },
})
