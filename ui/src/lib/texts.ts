// All texts of the UI in both languages, and the formatting of numbers.

import { formatTime } from './axes';
import type { FailureReason, OpenedFile, WindowName } from './backend';

const en = {
  decimal: '.',
  open: 'Open…',
  display: 'Display',
  export: 'Export…',
  emptyTitle: 'Drop an audio file here to see its spectrogram.',
  formats: 'WAV, AIFF, FLAC, ALAC, MP2, MP3, Vorbis, Opus and MKA',
  supported: 'Supported formats:',
  technicalDetails: 'Technical details',

  analysis: 'Analysis',
  fftSize: 'FFT size',
  window: 'Window',
  channel: 'Channel',
  fftHelp: 'What does the FFT size do?',
  fftMeaning:
    'The FFT cuts the sound into short blocks and measures how strong each frequency is in them. The size is the length of a block in samples.',
  fftChoice:
    'Large: frequencies are separated more finely, but moments blur. Small: moments are sharp, but frequencies blur. 4096 suits most files.',
  fftNow: (milliseconds: string, hertz: string) =>
    `Now a block lasts ${milliseconds}\u00a0ms, and frequencies are ${hertz}\u00a0Hz apart.`,
  windowHelp: 'What does the window do?',
  windowMeaning:
    'Each block is faded in and out before it is measured. Otherwise a tone would smear across all frequencies. The window is the shape of this fade. The method is always the FFT.',
  windowChoices: [
    ['Hann', 'Good for almost everything. Smearing drops quickly with distance.'],
    ['Hamming', 'Less smearing right next to a tone, but more of it further away.'],
    ['Blackman-Harris', 'Hardly any smearing, so very quiet tones show up next to loud ones. In return, lines are about twice as thick.'],
  ] as [string, string][],
  allChannels: 'All',
  average: 'Average',
  view: 'View',
  frequency: 'Frequency',
  linear: 'Linear',
  logarithmic: 'Log',
  colormap: 'Colour map',
  levelRange: 'Level range',
  brightest: 'Brightest colour',
  darkest: 'Darkest colour',
  reset: 'Reset',
  app: 'App',
  theme: 'Theme',
  themes: { system: 'System', light: 'Light', dark: 'Dark' },
  language: 'Language',
  systemLanguage: 'System',
  colormaps: { inferno: 'Inferno', magma: 'Magma', viridis: 'Viridis', greyscale: 'Greyscale' },

  mono: 'mono',
  stereo: 'stereo',
  left: 'Left',
  right: 'Right',
  channelName: (number: number) => `Channel ${number}`,
  channelCount: (count: number) => `${count} channels`,
  bits: 'bit',

  plot: 'Spectrogram. Arrow keys move the crosshair.',
  plotOf: (name: string, channel: string) => `Spectrogram of ${name}, ${channel}`,
  overview: 'Overview with the visible section',
  showAll: 'Show all',

  pointer: 'Pointer',
  time: 'Time',
  level: 'Level',
  point: (letter: string) => `Point ${letter}`,
  difference: 'From A to B',
  removePoints: 'Remove points',
  remove: 'Remove',
  hint: 'Point at the image to measure.',
  nextClick: [
    'A click sets point A.',
    'The next click sets point B and compares both.',
    'The next click starts a new measurement.',
  ],
  analysing: 'Analysing',
  damagedParts: 'Damaged parts are missing or shown as silence.',
  onlyFirst: (count: number) => `Only the first of ${count} files was opened.`,

  exportTitle: 'Export image',
  size: 'Size',
  sameAsWindow: 'Same as window',
  save: 'Save image…',
  copy: 'Copy to clipboard',
  working: 'Creating the image',
  saved: 'Image saved.',
  copied: 'Image copied.',
  saveFailed: 'The image could not be saved. Choose another folder and try again.',
  copyFailed: 'The image could not be copied. Try saving it instead.',
  exportWaits: 'Export is available as soon as the analysis is finished.',

  licenses: 'Open source licences',
  licensesIntro: 'The code of Hizz is licensed under the Mozilla Public License 2.0, except for the name and the icon. The app contains the following software. Many thanks to everyone who works on it.',
  licensesFailed: 'The licences could not be loaded.',
  sourceCode: 'Source code:',
  back: 'Back',

  shortcuts: 'Keyboard',
  shortcutList: (key: string): [string, string][] => [
    [`${key} O`, 'Open'],
    [`${key} E`, 'Export'],
    [`${key} ,`, 'Display'],
    [`${key} C`, 'Copy image'],
    ['← → ↑ ↓', 'Move crosshair'],
    ['Enter', 'Keep reading'],
    ['Esc', 'Remove points'],
    ['+ −', 'Zoom time'],
    ['Shift ↑ ↓', 'Zoom frequency'],
    ['Alt ← → ↑ ↓', 'Move section'],
    ['0', 'Show all'],
  ],
  mouseHelp: 'Mouse wheel zooms time, with Shift frequency. Drag to move the section.',

  failures: {
    notFound: 'The file no longer exists. Check whether it was moved or renamed.',
    permissionDenied: 'The file cannot be read because permission is missing. Check its access rights.',
    unsupported: 'This format is not supported.',
    protected: 'The file is copy-protected and cannot be shown.',
    noAudioTrack: 'The file does not contain an audio track.',
    damaged: 'The file is damaged and contains no readable audio.',
    io: 'The file could not be read. Check the drive and try again.',
    internal: 'The analysis stopped unexpectedly. The file may be damaged.',
  } as Record<FailureReason, string>,
  unsupportedFormat: (format: string) => `This format is not supported: ${format}.`,
  aacHelp: 'Convert the file to WAV with another program and open that instead. The spectrogram stays the same.',
};

export type Texts = typeof en;

const de: Texts = {
  decimal: ',',
  open: 'Öffnen…',
  display: 'Darstellung',
  export: 'Exportieren…',
  emptyTitle: 'Audiodatei hierher ziehen, um ihr Spektrogramm zu sehen.',
  formats: 'WAV, AIFF, FLAC, ALAC, MP2, MP3, Vorbis, Opus und MKA',
  supported: 'Unterstützte Formate:',
  technicalDetails: 'Technische Angaben',

  analysis: 'Analyse',
  fftSize: 'FFT-Größe',
  window: 'Fenster',
  channel: 'Kanal',
  fftHelp: 'Was bewirkt die FFT-Größe?',
  fftMeaning:
    'Die FFT zerlegt den Ton in kurze Blöcke und misst, wie stark jede Frequenz darin ist. Die Größe ist die Länge eines Blocks in Abtastwerten.',
  fftChoice:
    'Groß: Frequenzen werden feiner getrennt, dafür verschwimmen Zeitpunkte. Klein: Zeitpunkte sind scharf, dafür verschwimmen Frequenzen. 4096 passt für die meisten Dateien.',
  fftNow: (milliseconds, hertz) =>
    `Jetzt dauert ein Block ${milliseconds}\u00a0ms, und die Frequenzen liegen ${hertz}\u00a0Hz auseinander.`,
  windowHelp: 'Was bewirkt das Fenster?',
  windowMeaning:
    'Jeder Block wird vor dem Messen ein- und ausgeblendet. Sonst würde ein Ton über alle Frequenzen verschmieren. Das Fenster ist die Form dieser Blende. Die Methode ist immer die FFT.',
  windowChoices: [
    ['Hann', 'Gut für fast alles. Das Verschmieren nimmt mit dem Abstand schnell ab.'],
    ['Hamming', 'Weniger Verschmieren direkt neben einem Ton, dafür mehr in größerem Abstand.'],
    ['Blackman-Harris', 'Kaum Verschmieren, daher werden sehr leise Töne neben lauten sichtbar. Dafür sind Linien etwa doppelt so dick.'],
  ],
  allChannels: 'Alle',
  average: 'Mittelwert',
  view: 'Ansicht',
  frequency: 'Frequenz',
  linear: 'Linear',
  logarithmic: 'Log.',
  colormap: 'Farbtabelle',
  levelRange: 'Pegelbereich',
  brightest: 'Hellste Farbe',
  darkest: 'Dunkelste Farbe',
  reset: 'Zurücksetzen',
  app: 'App',
  theme: 'Design',
  themes: { system: 'System', light: 'Hell', dark: 'Dunkel' },
  language: 'Sprache',
  systemLanguage: 'System',
  colormaps: { inferno: 'Inferno', magma: 'Magma', viridis: 'Viridis', greyscale: 'Graustufen' },

  mono: 'Mono',
  stereo: 'Stereo',
  left: 'Links',
  right: 'Rechts',
  channelName: (number) => `Kanal ${number}`,
  channelCount: (count) => `${count} Kanäle`,
  bits: 'Bit',

  plot: 'Spektrogramm. Pfeiltasten bewegen das Fadenkreuz.',
  plotOf: (name, channel) => `Spektrogramm von ${name}, ${channel}`,
  overview: 'Übersicht mit dem sichtbaren Ausschnitt',
  showAll: 'Alles zeigen',

  pointer: 'Zeiger',
  time: 'Zeit',
  level: 'Pegel',
  point: (letter) => `Punkt ${letter}`,
  difference: 'Von A nach B',
  removePoints: 'Punkte entfernen',
  remove: 'Entfernen',
  hint: 'Zum Messen auf das Bild zeigen.',
  nextClick: [
    'Ein Klick setzt Punkt A.',
    'Der nächste Klick setzt Punkt B und vergleicht beide.',
    'Der nächste Klick beginnt eine neue Messung.',
  ],
  analysing: 'Analyse läuft',
  damagedParts: 'Beschädigte Stellen fehlen oder erscheinen als Stille.',
  onlyFirst: (count) => `Nur die erste von ${count} Dateien wurde geöffnet.`,

  exportTitle: 'Bild exportieren',
  size: 'Größe',
  sameAsWindow: 'Wie das Fenster',
  save: 'Bild speichern…',
  copy: 'In die Zwischenablage',
  working: 'Bild wird erstellt',
  saved: 'Bild gespeichert.',
  copied: 'Bild kopiert.',
  saveFailed: 'Das Bild konnte nicht gespeichert werden. Wähle einen anderen Ordner und versuche es erneut.',
  copyFailed: 'Das Bild konnte nicht kopiert werden. Speichere es stattdessen.',
  exportWaits: 'Der Export ist möglich, sobald die Analyse fertig ist.',

  licenses: 'Open-Source-Lizenzen',
  licensesIntro: 'Der Code von Hizz steht unter der Mozilla Public License 2.0, ausgenommen Name und Icon. Die App enthält die folgende Software. Vielen Dank an alle, die daran arbeiten.',
  licensesFailed: 'Die Lizenzen konnten nicht geladen werden.',
  sourceCode: 'Quellcode:',
  back: 'Zurück',

  shortcuts: 'Tastatur',
  shortcutList: (key) => [
    [`${key} O`, 'Öffnen'],
    [`${key} E`, 'Exportieren'],
    [`${key} ,`, 'Darstellung'],
    [`${key} C`, 'Bild kopieren'],
    ['← → ↑ ↓', 'Fadenkreuz bewegen'],
    ['Enter', 'Messwert festhalten'],
    ['Esc', 'Punkte entfernen'],
    ['+ −', 'Zeit zoomen'],
    ['Shift ↑ ↓', 'Frequenz zoomen'],
    ['Alt ← → ↑ ↓', 'Ausschnitt bewegen'],
    ['0', 'Alles zeigen'],
  ],
  mouseHelp: 'Das Mausrad zoomt die Zeit, mit Shift die Frequenz. Ziehen bewegt den Ausschnitt.',

  failures: {
    notFound: 'Die Datei ist nicht mehr vorhanden. Prüfe, ob sie verschoben oder umbenannt wurde.',
    permissionDenied: 'Die Datei kann nicht gelesen werden, weil die Berechtigung fehlt. Prüfe ihre Zugriffsrechte.',
    unsupported: 'Dieses Format wird nicht unterstützt.',
    protected: 'Die Datei ist kopiergeschützt und kann nicht gezeigt werden.',
    noAudioTrack: 'Die Datei enthält keine Tonspur.',
    damaged: 'Die Datei ist beschädigt und enthält keinen lesbaren Ton.',
    io: 'Die Datei konnte nicht gelesen werden. Prüfe das Laufwerk und versuche es erneut.',
    internal: 'Die Analyse wurde unerwartet beendet. Vielleicht ist die Datei beschädigt.',
  },
  unsupportedFormat: (format) => `Dieses Format wird nicht unterstützt: ${format}.`,
  aacHelp: 'Wandle die Datei mit einem anderen Programm in WAV um und öffne dann diese. Das Spektrogramm bleibt gleich.',
};

export const WINDOW_NAMES: Record<WindowName, string> = {
  hann: 'Hann',
  hamming: 'Hamming',
  blackmanHarris: 'Blackman-Harris',
};

export type Language = 'en' | 'de';

export function pickLanguage(setting: 'system' | Language, system: string | null): Language {
  if (setting !== 'system') return setting;
  return system?.toLowerCase().startsWith('de') ? 'de' : 'en';
}

export function textsFor(language: Language): Texts {
  return language === 'de' ? de : en;
}

/** Applies the decimal separator to a text with one number. */
export function localise(text: string, { decimal }: Texts): string {
  return text.replace('.', decimal).replace('-', '−');
}

export function levelText(level: number | null, texts: Texts): string {
  if (level === null) return '–';
  // The engine does not distinguish anything quieter.
  return level <= -160 ? '< −160 dBFS' : `${localise(level.toFixed(1), texts)} dBFS`;
}

/** Puts a plus sign in front of differences that are above zero. */
export function signed(text: string, value: number): string {
  return value > 0 ? `+${text}` : text;
}

/** `step` is what one pixel stands for, so no digits without meaning appear. */
export function frequencyText(hertz: number, step: number, texts: Texts): string {
  const digits = Math.min(3, Math.max(0, Math.ceil(-Math.log10(step))));
  if (Math.abs(hertz) < 1000) return `${localise(hertz.toFixed(Math.min(1, digits)), texts)} Hz`;
  return `${localise((hertz / 1000).toFixed(step >= 10 ? 2 : 3), texts)} kHz`;
}

export function timeText(seconds: number, step: number, texts: Texts): string {
  return localise(formatTime(seconds, Math.min(0.1, step)), texts);
}

export function secondsText(seconds: number, step: number, texts: Texts): string {
  const digits = Math.min(6, Math.max(1, Math.ceil(-Math.log10(step))));
  return `${localise(seconds.toFixed(digits), texts)} s`;
}

export function channelText(channel: number | null, count: number, texts: Texts): string {
  if (channel === null) return texts.average;
  if (count === 2) return channel === 0 ? texts.left : texts.right;
  return texts.channelName(channel + 1);
}

/** Technical details in one line. Unknown values are left out. */
export function detailsText(
  file: OpenedFile,
  bitsPerSecond: number,
  duration: number,
  texts: Texts,
): string {
  return [
    [...new Set([file.container, file.codec])].join(' '),
    localise(`${file.sampleRate / 1000} kHz`, texts),
    file.bitsPerSample ? `${file.bitsPerSample} ${texts.bits}` : '',
    file.channels === 1
      ? texts.mono
      : file.channels === 2
        ? texts.stereo
        : texts.channelCount(file.channels),
    bitsPerSecond > 0 ? `${Math.round(bitsPerSecond / 1000)} kbit/s` : '',
    duration > 0 ? formatTime(duration) : '',
  ]
    .filter(Boolean)
    .join(' · ');
}

