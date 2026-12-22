import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import sharedStrings from "../shared/strings/en.json";

/** The shared strings the desktop shows: those with a desktop key, as src/i18n/index.ts reads them. */
const desktopIds = new Set(Object.entries(sharedStrings as Record<string, { desktop?: string }>)
  .flatMap(([id, meta]) => (meta.desktop === undefined ? [] : [id])));
/**
 * The bundle's copy of shared/strings: only the strings the desktop shows, and of en.json only their
 * desktop keys. src/i18n/index.ts reads the whole files the same way (as the tests do); this leaves
 * the other apps' strings out of the bundle.
 */
const desktopStrings: Plugin = {
  name: "desktop-strings",
  enforce: "pre",
  transform(code, id) {
    const language = /[\\/]shared[\\/]strings[\\/]([\w-]+)\.json(?:\?|$)/.exec(id)?.[1];
    if (!language) return null;
    const entries = Object.entries(JSON.parse(code) as Record<string, { desktop?: string }>).filter(([key]) => desktopIds.has(key));
    const kept = language === "en" ? entries.map(([key, meta]) => [key, { desktop: meta.desktop }]) : entries;
    return { code: JSON.stringify(Object.fromEntries(kept)), map: null };
  },
};

export default defineConfig({
  plugins: [react(), desktopStrings],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    // Rust writes there (build output, generated schemas), never the window's code.
    watch: { ignored: ["**/src-tauri/**"] },
    // Every app's words (shared/strings), read by src/i18n/index.ts, are beside the desktop folder.
    fs: { allow: [".", "../shared/strings"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_*"],
  build: { target: "es2022" },
});
