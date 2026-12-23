// Texts, commands and state of the statistics. Only part of the version from the website, so
// nothing else may import this file directly. See `App.svelte`.

import { invoke } from '@tauri-apps/api/core';
import type { Language } from './texts';

export const STATISTICS_TEXTS = {
  en: {
    title: 'Statistics',
    question: `May this installation be counted anonymously? Once a month, ${__APP_NAME__} reports its operating system and whether it is new. Only sums are stored, with no ID number and nothing about you or your files. You can change this under “Display”.`,
    yes: 'Yes, count it',
    no: 'No',
    option: 'Be counted anonymously',
  },
  de: {
    title: 'Statistik',
    question: `Darf diese Installation anonym mitgezählt werden? Einmal im Monat meldet ${__APP_NAME__} das Betriebssystem und ob die Installation neu ist. Gespeichert werden nur Summen, keine Kennnummer und nichts über dich oder deine Dateien. Ändern kannst du das unter „Darstellung“.`,
    yes: 'Ja, mitzählen',
    no: 'Nein',
    option: 'Installation anonym zählen',
  },
} satisfies Record<Language, Record<string, string>>;

/** Rust decides whether there is something to report. This only gives it the chance to. */
const HOUR = 3_600_000;

export class Statistics {
  /** Whether the user allows reports, `null` until there is a decision. */
  allowed = $state<boolean | null>(null);
  /** The question must not flash up before the stored answer is known. */
  ready = $state(false);

  async start(): Promise<void> {
    this.allowed = await invoke<boolean | null>('statistics_choice');
    this.ready = true;
    setInterval(() => void this.#report(), HOUR);
    await this.#report();
  }

  /** Stays silent, also without a connection. */
  async #report(): Promise<void> {
    if (!this.allowed) return;
    try {
      // The website counts months in UTC as well.
      // eslint-disable-next-line svelte/prefer-svelte-reactivity -- never shown
      await invoke('report_use', { month: new Date().toISOString().slice(0, 7) });
    } catch (error) {
      console.error('installation not counted', error);
    }
  }

  async allow(allowed: boolean): Promise<void> {
    this.allowed = allowed;
    try {
      await invoke('allow_statistics', { allowed });
    } catch (error) {
      console.error(error);
    }
    await this.#report();
  }
}
