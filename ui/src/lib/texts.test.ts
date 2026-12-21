import { expect, test } from 'vitest';
import { frequencyText, levelText, pickLanguage, secondsText, textsFor, timeText } from './texts';

const en = textsFor('en');
const de = textsFor('de');

test('follows the system language unless one is chosen', () => {
  expect(pickLanguage('system', 'de-CH')).toBe('de');
  expect(pickLanguage('system', 'fr')).toBe('en');
  expect(pickLanguage('system', null)).toBe('en');
  expect(pickLanguage('en', 'de')).toBe('en');
});

test('formats readings with the separator of the language', () => {
  expect(levelText(-48.04, de)).toBe('−48,0 dBFS');
  expect(levelText(-160, en)).toBe('< −160 dBFS');
  expect(levelText(null, en)).toBe('–');
  expect(frequencyText(-8912, 40, de)).toBe('−8,91 kHz');
  expect(frequencyText(16801, 2, en)).toBe('16.801 kHz');
  expect(frequencyText(440.4, 40, en)).toBe('440 Hz');
  expect(frequencyText(440.4, 0.5, de)).toBe('440,4 Hz');
  expect(timeText(75.256, 0.01, de)).toBe('1:15,26');
  expect(secondsText(-3.018, 0.01, en)).toBe('−3.02 s');
});

test('has a reason for every shortcut in both languages', () => {
  const keys = (texts: typeof en) => texts.shortcutList('Ctrl').map(([key]) => key);
  expect(keys(de)).toEqual(keys(en));
});
