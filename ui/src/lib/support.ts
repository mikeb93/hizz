// Texts and commands of the support notice. Only part of the version from the website, so
// nothing else may import this file directly. See `App.svelte`.

import { invoke } from '@tauri-apps/api/core';
import type { Language } from './texts';

export const SUPPORT_TEXTS = {
  en: {
    title: 'Support',
    request: `Is ${__APP_NAME__} useful to you? It is free. A voluntary payment supports its development.`,
    support: 'Support',
    later: 'Later',
    never: "Don't show again",
    failed: 'The page could not be opened.',
  },
  de: {
    title: 'Unterstützung',
    request: `Ist ${__APP_NAME__} nützlich für dich? Die App ist kostenlos. Eine freiwillige Zahlung unterstützt die Entwicklung.`,
    support: 'Unterstützen',
    later: 'Später',
    never: 'Nicht mehr zeigen',
    failed: 'Die Seite konnte nicht geöffnet werden.',
  },
} satisfies Record<Language, Record<string, string>>;

/** Counts an analysed file. Returns whether to show the notice now. */
export function countFile(): Promise<boolean> {
  const now = new Date();
  // Days since 1970 in local time, so that a new day starts at midnight.
  const today = Math.floor(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate()) / 86_400_000);
  return invoke('count_file', { today });
}

export function silenceSupport(): Promise<void> {
  return invoke('silence_support');
}

export function openSupportPage(language: Language): Promise<void> {
  return invoke('open_support_page', { language });
}
