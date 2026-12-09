import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri expects a fixed port and no clearing of its output.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**", "**/crates/**"] } },
  envPrefix: ["VITE_", "TAURI_"],
  build: { target: "safari16", outDir: "dist", emptyOutDir: true, chunkSizeWarningLimit: 4000 },
});
