// Only part of the version from the website, like the files that import this one.

import { invoke } from '@tauri-apps/api/core';
import type { Language } from './texts';

/** Opens the page for downloads and support in the standard browser. */
export function openDownloadPage(language: Language): Promise<void> {
  return invoke('open_download_page', { language });
}
