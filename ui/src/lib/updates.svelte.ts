// Texts, commands and state of the updates. Only part of the version from the website, so
// nothing else may import this file directly. See `App.svelte`.

import { Channel, invoke } from '@tauri-apps/api/core';
import type { Language } from './texts';
import { openDownloadPage } from './website';

export const UPDATE_TEXTS = {
  en: {
    title: 'Updates',
    question: `May ${__APP_NAME__} look for a new version once a day? It loads a small file from its website and sends no usage data.`,
    yes: 'Yes, once a day',
    no: 'No',
    checking: 'Looking for updates',
    current: (version: string) => `You have the newest version (${version}).`,
    noAnswer: 'Looking for updates failed. Check the internet connection and try again.',
    available: (version: string) => `Version ${version} is available.`,
    install: 'Install and restart',
    installing: 'Installing the update',
    refused: 'The update was refused, because its signature is not valid. Nothing was changed.',
    failed: 'The update could not be installed. You can load the new version from the website.',
    page: 'Open download page',
    noBrowser: 'The page could not be opened.',
    later: 'Later',
    close: 'Close',
    daily: 'Look for updates daily',
    now: 'Check for updates',
  },
  de: {
    title: 'Updates',
    question: `Darf ${__APP_NAME__} einmal am Tag nach einer neuen Version suchen? Die App lädt dafür eine kleine Datei von ihrer Webseite und sendet keine Nutzungsdaten.`,
    yes: 'Ja, einmal am Tag',
    no: 'Nein',
    checking: 'Suche nach Updates',
    current: (version: string) => `Du hast die neueste Version (${version}).`,
    noAnswer: 'Die Suche nach Updates ist fehlgeschlagen. Prüfe die Internetverbindung und versuche es erneut.',
    available: (version: string) => `Version ${version} ist verfügbar.`,
    install: 'Installieren und neu starten',
    installing: 'Update wird installiert',
    refused: 'Das Update wurde abgelehnt, weil seine Signatur nicht gültig ist. Es wurde nichts verändert.',
    failed: 'Das Update konnte nicht installiert werden. Du kannst die neue Version von der Webseite laden.',
    page: 'Download-Seite öffnen',
    noBrowser: 'Die Seite konnte nicht geöffnet werden.',
    later: 'Später',
    close: 'Schließen',
    daily: 'Täglich nach Updates suchen',
    now: 'Nach Updates suchen',
  },
} satisfies Record<Language, Record<string, string | ((version: string) => string)>>;

type Step =
  | 'checking'
  | 'current'
  | 'noAnswer'
  | 'available'
  | 'installing'
  | 'refused'
  | 'failed'
  | 'noBrowser';

/** Rust decides whether a day has passed. This only gives it the chance to. */
const HOUR = 3_600_000;

export class Updates {
  /** Whether the user allows a daily check, `null` until there is a decision. */
  automatic = $state<boolean | null>(null);
  /** What the notice is about, or `null` if there is nothing to say. */
  step = $state<Step | null>(null);
  version = $state('');
  /** Loaded part of the update, 0 to 1. */
  progress = $state(0);
  /** The question must not flash up before the stored answer is known. */
  ready = $state(false);
  canInstall = $state(false);

  /** Reads the stored decision and looks for updates if that is allowed. */
  async start(): Promise<void> {
    const options = await invoke<{ automatic: boolean | null; canInstall: boolean }>(
      'update_options',
    );
    this.automatic = options.automatic;
    this.canInstall = options.canInstall;
    this.ready = true;
    setInterval(() => void this.#checkIfDue(), HOUR);
    await this.#checkIfDue();
  }

  /** Stays silent unless there is a new version. */
  async #checkIfDue(): Promise<void> {
    if (!this.automatic || this.step !== null) return;
    try {
      const version = await invoke<string | null>('look_for_update', { byHand: false });
      if (version !== null && this.step === null) this.#announce(version);
    } catch (error) {
      console.error('no information about updates', error);
    }
  }

  async check(): Promise<void> {
    if (this.step === 'checking' || this.step === 'installing') return;
    this.step = 'checking';
    try {
      const version = await invoke<string | null>('look_for_update', { byHand: true });
      if (version === null) this.step = 'current';
      else this.#announce(version);
    } catch {
      this.step = 'noAnswer';
    }
  }

  #announce(version: string) {
    this.version = version;
    this.step = 'available';
  }

  async allow(automatic: boolean): Promise<void> {
    this.automatic = automatic;
    try {
      await invoke('set_automatic_updates', { automatic });
    } catch (error) {
      console.error(error);
    }
    await this.#checkIfDue();
  }

  /** The app restarts if this succeeds. */
  async install(): Promise<void> {
    this.progress = 0;
    this.step = 'installing';
    const progress = new Channel<number>();
    progress.onmessage = (part) => (this.progress = part);
    try {
      await invoke('install_update', { progress });
    } catch (error) {
      this.step = error === 'refused' ? 'refused' : 'failed';
    }
  }

  async openPage(language: Language): Promise<void> {
    try {
      await openDownloadPage(language);
      this.step = null;
    } catch {
      this.step = 'noBrowser';
    }
  }
}
