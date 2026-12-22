// Draws the exported image: the current view with axes, colour scale and file details.

import icon from '../../../src-tauri/icons/128x128@2x.png?no-inline';
import { frequencyPosition, frequencyTicks, timeTicks } from './axes';
import { renderView } from './backend';
import { coloursOf } from './colormaps';
import { decodeImage } from './pixels';
import { localise, type Texts } from './texts';
import { contains, requestFor, type PlotView, type Reading } from './view';

export interface ImageSize {
  width: number;
  height: number;
  /** Pixels per point, so that text has a useful size. */
  scale: number;
}

export interface ImageColours {
  background: string;
  text: string;
  muted: string;
  marker: string;
}

export interface ImageContent {
  id: number;
  title: string;
  details: string;
  channels: { channel: number | null; name: string }[];
  view: PlotView;
  points: Reading[];
  /** Readings of the points as text. */
  readings: string[];
  colours: ImageColours;
  /** Shows icon and name of the app in the corner. */
  watermark: boolean;
  texts: Texts;
}

export const FIXED_SIZES: ImageSize[] = [
  { width: 1920, height: 1080, scale: 1.5 },
  { width: 3840, height: 2160, scale: 3 },
];

const FONT = 'system-ui, sans-serif';
const GAP = 6;

/** Shortens a text until it fits. */
function shorten(context: CanvasRenderingContext2D, text: string, width: number): string {
  if (context.measureText(text).width <= width) return text;
  let end = text.length;
  while (end > 0 && context.measureText(`${text.slice(0, end)}…`).width > width) end -= 1;
  return `${text.slice(0, end)}…`;
}

export async function drawImage(content: ImageContent, size: ImageSize) {
  const { view, colours, channels, texts } = content;
  const canvas = document.createElement('canvas');
  canvas.width = size.width;
  canvas.height = size.height;
  const context = canvas.getContext('2d');
  if (!context) throw new Error('canvas not available');

  /** Points to whole pixels. */
  const px = (points: number) => Math.round(points * size.scale);
  const write = (
    text: string,
    x: number,
    y: number,
    { align = 'left', colour = colours.muted, font = '', points = 12 } = {},
  ) => {
    context.font = `${font} ${px(points)}px ${FONT}`;
    context.fillStyle = colour;
    context.textAlign = align as CanvasTextAlign;
    context.textBaseline = 'middle';
    context.fillText(text, x, y);
  };

  context.fillStyle = colours.background;
  context.fillRect(0, 0, size.width, size.height);

  const left = px(70);
  const right = size.width - px(92);
  const top = px(66);
  const bottom = size.height - px(content.readings.length > 0 ? 58 : 36);
  const width = right - left;
  const height = Math.floor((bottom - top - px(GAP) * (channels.length - 1)) / channels.length);

  let end = size.width - px(16);
  if (content.watermark) {
    // Above the plot, so it never covers any data.
    write(__APP_NAME__, end, px(34), { align: 'right', font: '600', points: 16 });
    end -= context.measureText(__APP_NAME__).width + px(8 + 36);
    const image = new Image();
    image.src = icon;
    await image.decode();
    context.imageSmoothingQuality = 'high';
    context.drawImage(image, end, px(16), px(36), px(36));
    end -= px(16);
  }
  context.font = `600 ${px(16)}px ${FONT}`;
  const title = shorten(context, content.title, end - left);
  write(title, left, px(24), { colour: colours.text, font: '600', points: 16 });
  context.font = `${px(12)}px ${FONT}`;
  write(shorten(context, content.details, end - left), left, px(46));

  // One after another, so they share the same detailed analysis.
  for (const [index, { channel, name }] of channels.entries()) {
    const y = top + index * (height + px(GAP));
    context.fillStyle = '#000';
    context.fillRect(left, y, width, height);
    const request = { ...requestFor(content.id, channel, view, width, height), isFinal: true };
    context.putImageData(decodeImage(await renderView(request), width, height), left, y);

    for (const tick of frequencyTicks(view.frequency, view.scale, height / px(40))) {
      const position = y + (1 - tick.position) * height;
      write(localise(tick.label, texts), left - px(9), position, { align: 'right' });
    }
    if (name) {
      context.font = `${px(12)}px ${FONT}`;
      context.fillStyle = 'rgb(0 0 0 / 0.6)';
      context.fillRect(left + px(6), y + px(6), context.measureText(name).width + px(10), px(18));
      write(name, left + px(11), y + px(15.5), { colour: '#fff' });
    }
    const place = (point: Reading) => ({
      pointX: left + ((point.time - view.time[0]) / (view.time[1] - view.time[0])) * width,
      pointY: y + (1 - frequencyPosition(point.frequency, view.frequency, view.scale)) * height,
    });
    const [from, to] = content.points;
    if (from?.channel === channel && to?.channel === channel) {
      const [start, end] = [place(from), place(to)];
      context.save();
      context.beginPath();
      context.rect(left, y, width, height);
      context.clip();
      context.beginPath();
      context.moveTo(start.pointX, start.pointY);
      context.lineTo(end.pointX, end.pointY);
      context.lineWidth = 3 * size.scale;
      context.strokeStyle = 'rgb(0 0 0 / 0.6)';
      context.stroke();
      context.setLineDash([5 * size.scale, 4 * size.scale]);
      context.lineWidth = 1.5 * size.scale;
      context.strokeStyle = colours.marker;
      context.stroke();
      context.restore();
    }
    for (const [number, point] of content.points.entries()) {
      if (point.channel !== channel) continue;
      if (!contains(view.time, point.time) || !contains(view.frequency, point.frequency)) continue;
      const { pointX, pointY } = place(point);
      for (const [line, colour] of [
        [4, '#000'],
        [2, colours.marker],
      ] as const) {
        context.beginPath();
        context.arc(pointX, pointY, px(6), 0, 2 * Math.PI);
        context.lineWidth = px(line);
        context.strokeStyle = colour;
        context.stroke();
      }
      const labelX = pointX + px(pointX > right - px(30) ? -28 : 10);
      const labelY = pointY + px(pointY < y + px(28) ? 10 : -26);
      context.fillStyle = colours.marker;
      context.fillRect(labelX, labelY, px(18), px(17));
      write(number === 0 ? 'A' : 'B', labelX + px(9), labelY + px(9), {
        align: 'center',
        colour: '#06201d',
        font: '600',
      });
    }
  }

  const plotBottom = top + channels.length * height + (channels.length - 1) * px(GAP);
  for (const tick of timeTicks(view.time, width / px(90))) {
    write(localise(tick.label, texts), left + tick.position * width, plotBottom + px(16), {
      align: 'center',
    });
  }

  const scaleX = right + px(18);
  const colourScale = context.createLinearGradient(0, plotBottom, 0, top);
  const stops = coloursOf(view.colormap);
  stops.forEach((colour, index) => colourScale.addColorStop(index / (stops.length - 1), colour));
  context.fillStyle = colourScale;
  context.fillRect(scaleX, top, px(14), plotBottom - top);
  const [low, high] = view.level;
  const step = [5, 10, 20].find((step) => (high - low) / step <= 12) ?? 20;
  const levels = [high];
  for (let value = Math.floor(high / step) * step; value >= low; value -= step) {
    // Keeps some distance from the label at the top.
    if (high - value > (high - low) * 0.03) levels.push(value);
  }
  for (const value of levels) {
    const y = top + ((high - value) / (high - low)) * (plotBottom - top);
    const unit = value === high ? ' dBFS' : '';
    write(localise(String(value), texts) + unit, scaleX + px(21), y);
  }

  if (content.readings.length > 0) {
    write(content.readings.join('      '), left, size.height - px(20), { colour: colours.text });
  }
  return canvas;
}

export async function toPng(canvas: HTMLCanvasElement): Promise<Uint8Array> {
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'));
  if (!blob) throw new Error('image could not be encoded');
  return new Uint8Array(await blob.arrayBuffer());
}

export function toPixels(canvas: HTMLCanvasElement): Uint8Array {
  const context = canvas.getContext('2d');
  if (!context) throw new Error('canvas not available');
  const { data } = context.getImageData(0, 0, canvas.width, canvas.height);
  return new Uint8Array(data.buffer);
}
