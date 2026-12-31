import { defineConfig } from 'vite'
import react from '@vitejs/plugin-react'
import path from 'path'
import { readFileSync } from 'fs'

/** Puts the whale in the page itself, so it shows before any script runs. */
const splashWhale = {
  name: 'splash-whale',
  transformIndexHtml: (html: string) =>
    html.replace('<!-- whale -->', () => readFileSync(path.resolve(__dirname, 'src/assets/splash.html'), 'utf8')),
}

export default defineConfig(async () => ({
  plugins: [react(), splashWhale],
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
