/** Product name, injected by Vite from src-tauri/tauri.conf.json. */
declare const __APP_NAME__: string;
/** Version, injected by Vite from Cargo.toml. */
declare const __APP_VERSION__: string;
/** Where the app is distributed, injected by Vite. Empty during development. */
declare const __APP_VARIANT__: '' | 'direct' | 'mas' | 'msstore';

/** Created by scripts/licenses.mjs. */
declare module 'virtual:licenses' {
  const licenses: import('../../scripts/licenses.mjs').Licenses;
  export default licenses;
}
