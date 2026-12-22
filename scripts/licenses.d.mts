export interface Licenses {
  packages: {
    name: string;
    version: string;
    license: string;
    authors: string[];
    source: string;
    /** Positions in the list of texts. */
    texts: number[];
  }[];
  texts: string[];
}

export function collectLicenses(target?: string, features?: string[]): Licenses;
