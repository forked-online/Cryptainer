import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import path from 'path'
import { readFileSync } from 'fs'

/** Puts the mark in the page itself, so it shows before any script runs. */
const splashMark = {
  name: 'splash-mark',
  transformIndexHtml: (html: string) =>
    html.replace('<!-- mark -->', () => {
      const data = readFileSync(path.resolve(__dirname, 'src/assets/mark.webp')).toString('base64')
      return `<img alt="" decoding="sync" style="display: block; width: 100%" src="data:image/webp;base64,${data}">`
    }),
}

export default defineConfig(async () => ({
  plugins: [react(), splashMark],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
    hmr: {
      port: 1421,
    },
  },
  resolve: {
    alias: {
      '@': path.resolve(__dirname, './src'),
    },
  },
}))
