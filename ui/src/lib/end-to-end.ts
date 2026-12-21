// Uses the running app like a person would: open, zoom, measure, change settings, export.
// Only part of test builds. Expects a stereo file with 1 kHz on the left and 3 kHz on the
// right, both at -6 dBFS, see `format-44100-16-stereo.flac` in testdata/generate.mjs.

import { finishTest } from './backend';

const TIMEOUT = 20_000;

function sleep(milliseconds: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, milliseconds));
}

/** Waits until a condition is met. */
async function until<T>(what: string, check: () => T | null | undefined | false): Promise<T> {
  const start = performance.now();
  for (;;) {
    const result = check();
    if (result) return result;
    if (performance.now() - start > TIMEOUT) {
      throw new Error(`timeout: ${what}, footer: ${footer()}`);
    }
    await sleep(20);
  }
}

function find<T extends Element = HTMLElement>(selector: string, index = 0): T {
  const element = document.querySelectorAll<T>(selector)[index];
  if (!element) throw new Error(`missing: ${selector}`);
  return element;
}

const footer = () => find('footer').textContent.replaceAll(/\s+/g, ' ');
const times = () => find('.times').textContent.replaceAll(/\s+/g, ' ').trim();
const isReady = () => !document.querySelector('progress') && document.querySelector('.plot');

function choose(select: HTMLSelectElement, value: string) {
  select.value = value;
  select.dispatchEvent(new Event('change', { bubbles: true }));
}

/** Pointer event in a channel. The position counts from the lower left corner, 0 to 1. */
function point(type: string, channel: number, across: number, up: number) {
  const area = find('.channel', channel).getBoundingClientRect();
  const event = new PointerEvent(type, {
    bubbles: true,
    pointerId: 1,
    clientX: area.left + across * area.width,
    clientY: area.bottom - up * area.height,
  });
  find('.plot').dispatchEvent(event);
}

function wheel(deltaY: number, shiftKey: boolean) {
  const area = find('.plot').getBoundingClientRect();
  const clientX = area.left + area.width / 2;
  const clientY = area.top + area.height / 4;
  const init = { bubbles: true, cancelable: true, deltaY, shiftKey, clientX, clientY };
  find('.plot').dispatchEvent(new WheelEvent('wheel', init));
}

function press(key: string, target: EventTarget = find('.plot')) {
  target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
}

/** Row with the brightest colour in the middle column, 0 to 1 from the lower edge. */
function brightest(canvas: HTMLCanvasElement): number {
  const data = canvas
    .getContext('2d')
    ?.getImageData(Math.floor(canvas.width / 2), 0, 1, canvas.height).data;
  let best = 0;
  let row = 0;
  for (let y = 0; y < canvas.height; y += 1) {
    const sum = (data?.[y * 4] ?? 0) + (data?.[y * 4 + 1] ?? 0) + (data?.[y * 4 + 2] ?? 0);
    if (sum > best) [best, row] = [sum, y];
  }
  return best > 0 ? 1 - (row + 0.5) / canvas.height : -1;
}

function near(value: number, expected: number, tolerance: number, what: string) {
  if (Math.abs(value - expected) > tolerance) {
    throw new Error(`${what}: ${value} instead of ${expected}`);
  }
}

const NYQUIST = 22050;
/** The window lowers tones between two frequency steps by up to 1.5 dB. */
const TONE = /−[67][.,]\d dBFS/;

/** Reading of the crosshair alone. The kept points next to it also show levels. */
const reading = () =>
  (document.querySelector('footer dl dd')?.textContent ?? '').replaceAll(/\s+/g, ' ');

/**
 * Moves the crosshair onto a tone, like a person looking for the brightest spot. Events only
 * have whole coordinates, so the calculated place can be a pixel off. Returns the place.
 */
async function aim(channel: number, across: number, hertz: number, level: RegExp) {
  // The old level stays visible until the new one is known. So start where it is quiet.
  point('pointermove', channel, across, 0.75);
  await until('quiet place', () => /dBFS/.test(reading()) && !level.test(reading()));
  const { height } = find('.channel', channel).getBoundingClientRect();
  const seen: string[] = [];
  for (const offset of [0, 1, -1, 2, -2]) {
    const up = hertz / NYQUIST + offset / height;
    point('pointermove', channel, across, up);
    const start = performance.now();
    while (performance.now() - start < 1500) {
      await sleep(20);
      if (level.test(reading())) return up;
    }
    seen.push(reading());
  }
  throw new Error(`no ${String(level)} at ${hertz} Hz, but ${seen.join(' | ')}`);
}

const steps: [string, () => Promise<void>][] = [
  [
    'open: both channels show their tone',
    async () => {
      await until('image', () => brightest(find('.channel canvas')) > 0);
      await until('second image', () => brightest(find('.channel canvas', 1)) > 0);
      near(brightest(find('.channel canvas')), 1000 / NYQUIST, 0.01, 'left');
      near(brightest(find('.channel canvas', 1)), 3000 / NYQUIST, 0.01, 'right');
    },
  ],
  [
    'measure: the crosshair shows frequency and level',
    async () => {
      await aim(1, 0.5, 3000, TONE);
      near(Number(/([\d.,]+) kHz/.exec(reading())?.[1]?.replace(',', '.')), 3, 0.1, 'frequency');
    },
  ],
  [
    'measure: clicks keep two points and their difference',
    async () => {
      for (const [across, channel, hertz] of [
        [0.25, 0, 1000],
        [0.75, 1, 3000],
      ] as const) {
        const up = await aim(channel, across, hertz, TONE);
        point('pointerdown', channel, across, up);
        point('pointerup', channel, across, up);
        await until('point', () => document.querySelectorAll('.point').length === channel + 1);
      }
      await until('difference', () => find('footer dl').children.length === 4);
      if (!/[+−]?[01][.,]\d dB(?!F)/.test(footer())) throw new Error(`difference: ${footer()}`);
    },
  ],
  [
    'zoom: the wheel enlarges time and, with Shift, frequency',
    async () => {
      const before = times();
      wheel(-200, false);
      await until('new times', () => times() !== before);
      await until('overview', () => document.querySelector('.overview canvas'));
      const labels = find('.frequencies').textContent;
      wheel(-200, true);
      await until('new frequencies', () => find('.frequencies').textContent !== labels);
      press('0');
      await until('everything', () => times() === before);
      if (document.querySelector('.overview')) throw new Error('overview still visible');
    },
  ],
  [
    'zoom: by keyboard',
    async () => {
      const before = times();
      press('ArrowRight');
      press('+');
      press('+');
      await until('new times', () => times() !== before);
      press('0');
      await until('everything', () => times() === before);
    },
  ],
  [
    'settings: FFT size, window and channel work in the running app',
    async () => {
      for (const [index, value] of [
        [0, '16384'],
        [1, 'blackmanHarris'],
      ] as const) {
        const start = performance.now();
        choose(find<HTMLSelectElement>('aside select', index), value);
        await sleep(100);
        await until('analysis', isReady);
        await aim(0, 0.5, 1000, TONE);
        const seconds = (performance.now() - start) / 1000;
        if (seconds > 3) throw new Error(`${value} took ${seconds.toFixed(1)} s`);
      }
      choose(find<HTMLSelectElement>('aside select', 2), 'average');
      await until('one channel', () => document.querySelectorAll('.channel').length === 1);
      // Half the power is 3 dB less.
      await aim(0, 0.5, 1000, /−(9|10)[.,]\d dBFS/);
      choose(find<HTMLSelectElement>('aside select', 2), 'all');
      await until('two channels', () => document.querySelectorAll('.channel').length === 2);
    },
  ],
  [
    'view: a logarithmic axis moves the tone, a colour map changes its colour',
    async () => {
      const colour = () => {
        const canvas = find<HTMLCanvasElement>('.channel canvas');
        const y = Math.floor((1 - brightest(canvas)) * canvas.height);
        const context = canvas.getContext('2d');
        return String(context?.getImageData(canvas.width / 2, y, 1, 1).data);
      };
      const before = colour();
      find<HTMLInputElement>('input[value=greyscale]').click();
      await until('other colour', () => colour() !== before);
      find<HTMLInputElement>('input[value=logarithmic]').click();
      const expected = Math.log(1000 / 20) / Math.log(NYQUIST / 20);
      await until('other position', () => {
        return Math.abs(brightest(find('.channel canvas')) - expected) < 0.02;
      });
    },
  ],
  [
    'licences: the notices of all packages are part of the app',
    async () => {
      find('aside section:last-child > button').click();
      await until('list', () => document.querySelectorAll('main li').length > 150);
      press('Escape', window);
      await until('spectrogram', () => document.querySelector('.channel canvas'));
    },
  ],
  [
    'export: the image is written and copied',
    async () => {
      find('header button', 1).click();
      await until('panel', () => document.querySelector('aside input[name=size]'));
      find<HTMLInputElement>('aside input[name=size]', 1).click();
      for (const button of [0, 1]) {
        await until('button', () => !find<HTMLButtonElement>('aside button', button).disabled);
        const status = () => find('aside [role=status]').textContent.trim();
        const before = button === 0 ? '' : status();
        find('aside button', button).click();
        await until('result', () => {
          const isIdle = !find<HTMLButtonElement>('aside button', button).disabled;
          return isIdle && status() !== '' && status() !== before;
        });
        // Without a desktop, as in CI, there may be no clipboard.
        if (button === 0 && document.querySelector('aside .failed')) throw new Error(status());
      }
    },
  ],
];

/** The real mouse can rest or move over the window and must not disturb the test. */
function ignoreRealMouse() {
  for (const type of ['pointermove', 'pointerdown', 'pointerup', 'pointerleave', 'wheel']) {
    const stop = (event: Event) => {
      if (event.isTrusted) event.stopImmediatePropagation();
    };
    window.addEventListener(type, stop, { capture: true });
  }
}

let started = false;

/** Runs once, although the steps start further analyses. */
export async function endToEnd() {
  if (started) return;
  started = true;
  ignoreRealMouse();
  const lines: string[] = [navigator.userAgent];
  let failed = false;
  for (const [name, run] of steps) {
    try {
      await run();
      lines.push(`ok      ${name}`);
    } catch (error) {
      failed = true;
      lines.push(`FAILED  ${name}: ${error instanceof Error ? error.message : String(error)}`);
      break;
    }
  }
  await finishTest(lines.join('\n'), !failed);
}
