import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  // The content security policy does not allow inlined files.
  build: {
    assetsInlineLimit: 0,
    // The floating player is a small page of its own.
    rollupOptions: { input: ["index.html", "overlay.html"] },
  },
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
});
