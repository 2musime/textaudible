import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// C1: the dev server binds to localhost only and the production build inlines
// every asset. Nothing is fetched from a CDN at build or run time (NFR-3.6).
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
  },
  build: {
    target: "es2021",
    outDir: "dist",
    emptyOutDir: true,
    assetsInlineLimit: 0,
  },
});
