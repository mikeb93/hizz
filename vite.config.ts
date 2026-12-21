import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vitest/config';

// The product name is defined once, in the Tauri configuration.
const tauriConfig = JSON.parse(
  readFileSync(new URL('./src-tauri/tauri.conf.json', import.meta.url), 'utf8'),
) as { productName: string };

export default defineConfig({
  root: 'ui',
  plugins: [svelte()],
  define: { __APP_NAME__: JSON.stringify(tauriConfig.productName) },
  clearScreen: false,
  server: { host: 'localhost', port: 1420, strictPort: true },
  build: {
    outDir: fileURLToPath(new URL('./dist', import.meta.url)),
    emptyOutDir: true,
    // Safari 15 ships with macOS 12, the oldest supported system.
    target: ['safari15', 'chrome107'],
  },
  resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
  test: { environment: 'jsdom' },
});
