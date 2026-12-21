// Generates synthetic audio files in testdata/generated (not checked in).
// Samples are computed here, so every expected value is known exactly.
// ffmpeg is only used as a development tool to encode the compressed formats.
//
// Usage: npm run testdata

import { Buffer } from 'node:buffer';
import { spawnSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';

const OUT = fileURLToPath(new URL('./generated/', import.meta.url));
const SECONDS = 2;
const RATES = [44100, 48000, 96000];
const LEFT_HZ = 1000;
const RIGHT_HZ = 3000;

/** Deterministic noise, so repeated runs give identical source files. */
function randomSource(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function signal(seconds, rate, sampleAt) {
  return Float64Array.from({ length: Math.round(seconds * rate) }, (_, i) => sampleAt(i / rate, i));
}

function sine(hz, amplitude, seconds, rate) {
  return signal(seconds, rate, (t) => amplitude * Math.sin(2 * Math.PI * hz * t));
}

/** Interleaves the channels into a PCM WAV file with 16 or 24 bits. */
function wav(channels, rate, bits) {
  const bytes = bits / 8;
  const frames = channels[0].length;
  const dataSize = frames * channels.length * bytes;
  const buffer = Buffer.alloc(44 + dataSize);
  buffer.write('RIFF', 0, 'ascii');
  buffer.writeUInt32LE(36 + dataSize, 4);
  buffer.write('WAVEfmt ', 8, 'ascii');
  buffer.writeUInt32LE(16, 16);
  buffer.writeUInt16LE(1, 20);
  buffer.writeUInt16LE(channels.length, 22);
  buffer.writeUInt32LE(rate, 24);
  buffer.writeUInt32LE(rate * channels.length * bytes, 28);
  buffer.writeUInt16LE(channels.length * bytes, 32);
  buffer.writeUInt16LE(bits, 34);
  buffer.write('data', 36, 'ascii');
  buffer.writeUInt32LE(dataSize, 40);

  const max = 2 ** (bits - 1) - 1;
  let offset = 44;
  for (let i = 0; i < frames; i += 1) {
    for (const channel of channels) {
      const value = Math.round(Math.max(-1, Math.min(1, channel[i])) * max);
      buffer.writeIntLE(value, offset, bytes);
      offset += bytes;
    }
  }
  return buffer;
}

function save(name, content) {
  writeFileSync(join(OUT, name), content);
}

function encode(source, target, args) {
  const result = spawnSync(
    'ffmpeg',
    ['-v', 'error', '-y', '-i', join(OUT, source), ...args, join(OUT, target)],
    { encoding: 'utf8' },
  );
  if (result.error) throw new Error(`ffmpeg could not be started: ${result.error.message}`);
  if (result.status !== 0) throw new Error(`ffmpeg failed for ${target}:\n${result.stderr}`);
}

// Some ffmpeg builds lack libvorbis. The built-in encoder only supports stereo and
// distorts the signal, so its files are no use for checking levels.
const encoders = spawnSync('ffmpeg', ['-hide_banner', '-encoders'], { encoding: 'utf8' });
if (encoders.error) throw new Error(`ffmpeg could not be started: ${encoders.error.message}`);
const hasLibvorbis = encoders.stdout.includes(' libvorbis ');
const vorbisArgs = hasLibvorbis
  ? ['-c:a', 'libvorbis', '-q:a', '6']
  : ['-c:a', 'vorbis', '-strict', 'experimental', '-b:a', '192k'];

rmSync(OUT, { recursive: true, force: true });
mkdirSync(OUT, { recursive: true });

// Signals with a known result.
const rate = 48000;
const random = randomSource(1);
const sweepSeconds = 5;
const sweepRatio = Math.log(20000 / 20);
save('signal-sine-0dbfs.wav', wav([sine(LEFT_HZ, 1, SECONDS, rate)], rate, 24));
save('signal-sine-minus20dbfs.wav', wav([sine(LEFT_HZ, 0.1, SECONDS, rate)], rate, 24));
save('signal-silence.wav', wav([signal(SECONDS, rate, () => 0)], rate, 24));
save('signal-noise.wav', wav([signal(SECONDS, rate, () => random() - 0.5)], rate, 24));
save('signal-impulse.wav', wav([signal(SECONDS, rate, (_, i) => (i === rate ? 1 : 0))], rate, 24));
save('signal-short.wav', wav([sine(LEFT_HZ, 0.5, 0.01, rate)], rate, 24));
save(
  'signal-sweep.wav',
  wav(
    [
      signal(sweepSeconds, rate, (t) => {
        const cycles = ((20 * sweepSeconds) / sweepRatio) * (Math.exp((t / sweepSeconds) * sweepRatio) - 1);
        return 0.5 * Math.sin(2 * Math.PI * cycles);
      }),
    ],
    rate,
    24,
  ),
);

// Every format, with a different frequency per channel to reveal swapped channels.
for (const hz of RATES) {
  for (const layout of ['mono', 'stereo']) {
    const channels = [sine(LEFT_HZ, 0.5, SECONDS, hz)];
    if (layout === 'stereo') channels.push(sine(RIGHT_HZ, 0.5, SECONDS, hz));

    for (const bits of [16, 24]) {
      const base = `format-${hz}-${bits}-${layout}`;
      const source = `${base}.wav`;
      save(source, wav(channels, hz, bits));
      encode(source, `${base}.aiff`, ['-c:a', bits === 16 ? 'pcm_s16be' : 'pcm_s24be']);
      encode(source, `${base}.flac`, [
        '-c:a', 'flac',
        '-sample_fmt', bits === 16 ? 's16' : 's32',
        '-bits_per_raw_sample', String(bits),
      ]);
      encode(source, `${base}-alac.m4a`, [
        '-c:a', 'alac',
        '-sample_fmt', bits === 16 ? 's16p' : 's32p',
        '-bits_per_raw_sample', String(bits),
      ]);
    }

    // Lossy formats have no bit depth. MP3 ends at 48 kHz, Opus always decodes to 48 kHz.
    const source = `format-${hz}-24-${layout}.wav`;
    const base = `format-${hz}-${layout}`;
    encode(source, `${base}-aac.m4a`, ['-c:a', 'aac', '-b:a', '192k']);
    if (hasLibvorbis) {
      encode(source, `${base}-vorbis.ogg`, vorbisArgs);
    } else {
      console.warn(`Skipped ${base}-vorbis.ogg: this ffmpeg build has no libvorbis`);
    }
    if (hz <= 48000) encode(source, `${base}.mp3`, ['-c:a', 'libmp3lame', '-b:a', '192k']);
    if (hz === 48000) encode(source, `${base}.opus`, ['-c:a', 'libopus', '-b:a', '128k']);
  }
}

// The sweep sounds different at every moment, so it shows whether jumping within a
// file ends up at the right position.
const sweep = 'signal-sweep.wav';
encode(sweep, 'sweep.aiff', ['-c:a', 'pcm_s24be']);
encode(sweep, 'sweep.flac', ['-c:a', 'flac']);
encode(sweep, 'sweep.mp3', ['-c:a', 'libmp3lame', '-b:a', '192k']);
encode(sweep, 'sweep.opus', ['-c:a', 'libopus', '-b:a', '128k']);
encode(sweep, 'sweep-alac.m4a', ['-c:a', 'alac']);
encode(sweep, 'sweep-aac.m4a', ['-c:a', 'aac', '-b:a', '192k']);
encode(sweep, 'sweep-vorbis.ogg', ['-ac', '2', ...vorbisArgs]);

// A tone that starts after exactly one second shows whether the time axis is right.
// The faint noise in front of it is there because ffmpeg's AAC encoder can hang on silence.
const start = 'start.wav';
save(
  start,
  wav([signal(SECONDS, rate, (t) => (t < 1 ? 0 : 0.5 * Math.sin(2 * Math.PI * LEFT_HZ * t)) + 0.001 * (random() - 0.5))], rate, 24),
);
encode(start, 'start.mp3', ['-c:a', 'libmp3lame', '-b:a', '192k']);
encode(start, 'start-aac.m4a', ['-c:a', 'aac', '-b:a', '192k']);
if (hasLibvorbis) encode(start, 'start-vorbis.ogg', vorbisArgs);
for (const part of [1, 2]) {
  encode(start, `start-${part}.opus`, ['-c:a', 'libopus', '-b:a', '128k', '-serial_offset', String(part)]);
}
// Several recordings in one file, as some web radio recorders write them.
save('start-joined.opus', Buffer.concat([1, 2].map((part) => readFileSync(join(OUT, `start-${part}.opus`)))));

// Damaged and unsupported files. They must never crash the application.
const intact = wav([sine(LEFT_HZ, 0.5, SECONDS, rate)], rate, 16);
const corrupted = Buffer.from(intact);
for (let i = 0; i < 2000; i += 1) {
  corrupted[Math.floor(random() * corrupted.length)] = Math.floor(random() * 256);
}
save('broken-empty.wav', Buffer.alloc(0));
save('broken-truncated.wav', intact.subarray(0, Math.floor(intact.length / 3)));
save('broken-random.wav', corrupted);
save('broken-not-audio.flac', Buffer.from('This is not an audio file.\n'));
encode('format-48000-16-stereo.wav', 'unsupported.wv', ['-c:a', 'wavpack']);
encode('format-48000-16-stereo.wav', 'unsupported-ac3.mp4', ['-c:a', 'ac3']);
encode('format-48000-16-stereo.wav', 'unsupported-surround.m4a', ['-ac', '6', '-c:a', 'aac']);
if (encoders.stdout.includes(' aac_at ')) {
  // Only macOS can create HE-AAC here. The profiles are HE-AAC and HE-AAC v2.
  for (const profile of ['4', '28']) {
    encode('format-48000-16-stereo.wav', `unsupported-heaac-${profile}.m4a`, [
      '-c:a', 'aac_at', '-profile:a', profile, '-b:a', '32k',
    ]);
  }
  // HE-AAC that the header describes as ordinary AAC with half the sample rate.
  encode('unsupported-heaac-4.m4a', 'heaac.aac', ['-c', 'copy']);
  encode('heaac.aac', 'hidden.m4a', ['-c', 'copy', '-bsf:a', 'aac_adtstoasc']);
  const hidden = readFileSync(join(OUT, 'hidden.m4a'));
  // The rate follows 28 bytes after the name of the sample entry.
  hidden.writeUInt16BE(24000, hidden.indexOf('mp4a', hidden.indexOf('stsd')) + 28);
  save('unsupported-heaac-hidden.m4a', hidden);
  for (const name of ['heaac.aac', 'hidden.m4a']) rmSync(join(OUT, name));
}
// A video without sound.
encode('signal-silence.wav', 'no-audio.mp4', [
  '-f', 'lavfi', '-i', 'color=s=64x64:d=1', '-map', '1:v', '-c:v', 'mpeg4',
]);

console.log(`Test files written to ${OUT}`);
