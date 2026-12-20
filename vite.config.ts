import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "node:path";
import process from "node:process";

const host = process.env.TAURI_DEV_HOST;

// Two windows, two entry points: the floating player and the settings window.
export default defineConfig(() => ({
  plugins: [react()],
  clearScreen: false,
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        player: resolve(__dirname, "player.html"),
        settings: resolve(__dirname, "settings.html"),
      },
    },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: "ws", host, port: 1421 } : undefined,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
}));
