interface Latest {
  version: string;
  platforms: Record<string, { url: string; signature: string }>;
}

export function fill(page: string, values: Record<string, string>): string;
export function parseContact(text: string | undefined): Record<string, string>;
export function checkUpdates(latest: Latest, version: string, readUpdate: (name: string) => Buffer): void;
