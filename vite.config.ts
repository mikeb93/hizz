import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import type { Plugin } from 'vite';
import { defineConfig } from 'vitest/config';
import { collectLicenses } from './scripts/licenses.mjs';

// The product name is defined once, in the Tauri configuration.
const tauriConfig = JSON.parse(
  readFileSync(new URL('./src-tauri/tauri.conf.json', import.meta.url), 'utf8'),
) as { productName: string };

const version = /^version = "(.+)"/m.exec(
  readFileSync(new URL('./Cargo.toml', import.meta.url), 'utf8'),
)?.[1];

// src-tauri/build.rs reads the same variable. The code of other variants is left out.
const variant = process.env.APP_VARIANT ?? '';
if (!['', 'direct', 'mas', 'msstore'].includes(variant)) {
  throw new Error(`unknown APP_VARIANT: ${variant}`);
}

/** Provides the license notices as a module, always matching what is built. */
function licenses(): Plugin {
  const id = '\0virtual:licenses';
  return {
    name: 'licenses',
    resolveId: (source) => (source === 'virtual:licenses' ? id : undefined),
    load(source) {
      if (source !== id) return undefined;
      const features = variant === 'direct' ? ['updates'] : [];
      const content = JSON.stringify(
        collectLicenses(process.env.TAURI_ENV_TARGET_TRIPLE, features),
      );
      return `export default JSON.parse(${JSON.stringify(content)});`;
    },
  };
}

export default defineConfig({
  root: 'ui',
  plugins: [svelte(), licenses()],
  define: {
    __APP_NAME__: JSON.stringify(tauriConfig.productName),
    __APP_VERSION__: JSON.stringify(version),
    __APP_VARIANT__: JSON.stringify(variant),
  },
  clearScreen: false,
  server: { host: 'localhost', port: 1420, strictPort: true },
  build: {
    outDir: fileURLToPath(new URL('./dist', import.meta.url)),
    emptyOutDir: true,
    // Safari 15 ships with macOS 12, the oldest supported system.
    target: ['safari15', 'chrome107'],
  },
  resolve: process.env.VITEST ? { conditions: ['browser'] } : undefined,
  test: { environment: 'jsdom', include: ['src/**/*.test.ts', '../scripts/*.test.ts'] },
});
