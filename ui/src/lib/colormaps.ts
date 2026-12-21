import type { ColormapName } from './backend';

// Samples of the tables in crates/engine/src/colormap.rs, close enough for a smooth scale.
const COLOURS: Record<ColormapName, string> = {
  inferno:
    '#000004 #0b0724 #210c4a #3d0965 #57106e #71196e #8a226a #a32c61 #bc3754 #d04545 #e35933 #f1711f #f98c0a #fcaa0f #f9c932 #f2e865 #fcffa4',
  magma:
    '#000004 #0a0822 #1d1147 #36106b #51127c #6a1c81 #832681 #9c2e7f #b73779 #cf4070 #e55064 #f4695c #fb8761 #fea571 #fec287 #fde0a1 #fcfdbf',
  viridis:
    '#440154 #48186a #472d7b #424086 #3b528b #33638d #2c728e #26828e #21918c #1f9f88 #27ad81 #3dbc74 #5cc863 #81d34d #aadc32 #d5e21a #fde725',
  greyscale: '#000000 #ffffff',
};

export const COLORMAPS = Object.keys(COLOURS) as ColormapName[];

/** Evenly spaced colours from quiet to loud. */
export function coloursOf(name: ColormapName): string[] {
  return COLOURS[name].split(' ');
}

export function gradient(name: ColormapName, direction: 'to top' | 'to right'): string {
  return `linear-gradient(${direction}, ${coloursOf(name).join(', ')})`;
}
