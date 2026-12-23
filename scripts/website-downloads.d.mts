interface Release {
  assets: { name: string; download_count: number }[];
}

export const TABLES: string;
export function countPackages(releases: Release[]): Record<'macos' | 'windows' | 'linux', number>;
export function createSql(releases: Release[], now: Date): string;
