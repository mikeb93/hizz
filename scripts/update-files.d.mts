interface Entry {
  url: string;
  signature: string;
}

export const MACOS_UPDATE: string;
export function checkSignature(content: Buffer, signature: string, publicKey: string): string | undefined;
export function sign(file: string, forVersion: string, env?: Record<string, string>): string;
export function manifest(
  forVersion: string,
  entries: { macos?: Entry; windows?: Entry; linux: string },
): { version: string; pub_date: string; platforms: Record<string, Entry> };
