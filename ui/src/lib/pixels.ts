const COLOURS = 256;
const PALETTE_BYTES = COLOURS * 4;

/**
 * Turns the answer of the engine into an image. It consists of a palette with
 * 256 RGBA colours, followed by one colour number per pixel.
 */
export function decodeImage(buffer: ArrayBuffer, width: number, height: number): ImageData {
  const palette = new Uint32Array(buffer, 0, COLOURS);
  const numbers = new Uint8Array(buffer, PALETTE_BYTES);
  // Both arrays use the same byte order, so whole colours can be copied.
  const colours = new Uint32Array(numbers.length);
  for (let index = 0; index < numbers.length; index += 1) {
    colours[index] = palette[numbers[index] as number] as number;
  }
  return new ImageData(new Uint8ClampedArray(colours.buffer), width, height);
}
