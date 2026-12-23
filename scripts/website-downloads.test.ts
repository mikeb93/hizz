// @vitest-environment node
import { expect, test, vi } from 'vitest';
import { countPackages, createSql } from './website-downloads.mjs';

interface Env {
  ASSETS: { fetch: () => Promise<Response> };
  DB?: unknown;
  STATS_PASSWORD?: string;
}
interface Worker {
  fetch(request: Request, env: Env, context: { waitUntil(work: Promise<void>): void }): Promise<Response>;
}
// Not a literal, because the script of the website has no types.
const path = '../website/_worker.js';
const worker = ((await import(path)) as { default: Worker }).default;

const site = 'https://example.com';
const dmg = '/downloads/Hizz-1.2.3-macos.dmg';

/** Requests a file and returns the systems that were counted. */
async function counted(address: string, init: RequestInit = {}, status = 200) {
  const systems: string[] = [];
  const DB = {
    prepare: () => ({
      bind: (_month: string, system: string) => ({ run: async () => void systems.push(system) }),
    }),
  };
  const work: Promise<void>[] = [];
  const env = { ASSETS: { fetch: async () => new Response('file', { status }) }, DB };
  await worker.fetch(new Request(site + address, init), env, { waitUntil: (w) => void work.push(w) });
  await Promise.all(work);
  return systems;
}

test('counts every download once and nothing else', async () => {
  expect(await counted(dmg)).toEqual(['macos']);
  expect(await counted('/downloads/Hizz-1.2.3-windows-x64-setup.exe')).toEqual(['windows']);
  expect(await counted('/downloads/Hizz-1.2.3-linux-amd64.deb')).toEqual(['linux']);
  expect(await counted(dmg, { headers: { Range: 'bytes=0-99' } })).toEqual(['macos']);

  expect(await counted(dmg, { headers: { Range: 'bytes=100-' } })).toEqual([]);
  expect(await counted(dmg, { method: 'HEAD' })).toEqual([]);
  expect(await counted(dmg, {}, 404)).toEqual([]);
  expect(await counted('/downloads/other.txt')).toEqual([]);
});

test('counts a new installation as active as well and stores nothing else', async () => {
  const month = new Date().toISOString().slice(0, 7);
  const report = async (address: string, method = 'POST') => {
    const values: string[] = [];
    const DB = {
      prepare: () => ({
        bind: (...bound: string[]) => ({ run: async () => void values.push(...bound) }),
      }),
    };
    const env = { ASSETS: { fetch: async () => new Response('page') }, DB };
    const response = await worker.fetch(new Request(site + address, { method }), env, { waitUntil: () => {} });
    return { status: response.status, values };
  };
  expect(await report('/count/new/linux')).toEqual({
    status: 204,
    values: [month, 'new', 'linux', month, 'active', 'linux'],
  });
  expect(await report('/count/active/macos')).toEqual({ status: 204, values: [month, 'active', 'macos'] });

  expect((await report('/count/new/linux', 'GET')).values).toEqual([]);
  expect((await report('/count/new/other')).values).toEqual([]);
  expect((await report('/count/new/linux/more')).values).toEqual([]);
});

test('tells the app to try again if the database does not work', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const env = { ASSETS: { fetch: async () => new Response('page') } };
  const request = new Request(`${site}/count/new/macos`, { method: 'POST' });
  expect((await worker.fetch(request, env, { waitUntil: () => {} })).status).toBe(503);
});

test('delivers downloads without a working database', async () => {
  vi.spyOn(console, 'error').mockImplementation(() => {});
  const broken = {
    prepare: () => {
      throw new Error('limit reached');
    },
  };
  for (const DB of [undefined, broken]) {
    const work: Promise<void>[] = [];
    const env = { ASSETS: { fetch: async () => new Response('file') }, DB };
    const response = await worker.fetch(new Request(site + dmg), env, {
      waitUntil: (w) => void work.push(w),
    });
    expect(await response.text()).toBe('file');
    await expect(Promise.all(work)).resolves.toBeDefined();
  }
});

test('shows the numbers only with the password', async () => {
  const month = new Date().toISOString().slice(0, 7);
  const checked = new Date().toISOString().slice(0, 10);
  const github = [
    { month: '2020-01', system: 'macos', total: 1000, checked },
    { month, system: 'macos', total: 1030, checked },
  ];
  const app = [
    { month: '2020-01', kind: 'new', system: 'macos', count: 7 },
    { month: '2020-01', kind: 'active', system: 'macos', count: 7 },
    { month, kind: 'new', system: 'windows', count: 2 },
    { month, kind: 'active', system: 'windows', count: 2 },
    { month, kind: 'active', system: 'macos', count: 6 },
  ];
  const DB = {
    prepare: () => ({}),
    batch: async () => [
      { results: [{ month, system: 'linux', count: 4 }] },
      { results: github },
      { results: app },
    ],
  };
  const open = async (password: string | undefined, given?: string) => {
    const headers = given === undefined ? undefined : { Authorization: `Basic ${btoa(`me:${given}`)}` };
    const env = { ASSETS: { fetch: async () => new Response() }, DB, STATS_PASSWORD: password };
    return worker.fetch(new Request(`${site}/stats`, { headers }), env, { waitUntil: () => {} });
  };

  for (const [password, given] of [['secret'], ['secret', 'wrong'], ['secret', ''], [undefined, ''], ['', '']]) {
    const response = await open(password, given);
    expect(response.status).toBe(401);
    expect(await response.text()).not.toContain('1,034');
  }
  const response = await open('secret', 'secret');
  expect(response.status).toBe(200);
  const numbers = [...(await response.text()).matchAll(/<dd>(.+?)<\/dd>/g)].map((match) => match[1]);
  // The total of GitHub in the month before is not counted again.
  expect(numbers.slice(0, 3)).toEqual(['34', '34', '1,034']);
  expect(numbers.slice(3, 6)).toEqual(['2', '2', '9']);
  // This month and the last one. There is no total of active installations.
  expect(numbers.slice(6)).toEqual(['8', '0']);
});

test('leaves out what the workflow of the website downloads from GitHub', () => {
  const asset = (name: string, download_count: number) => ({ name, download_count });
  const releases = [
    { assets: [asset('Hizz-1.1.0-macos.dmg', 9), asset('website-updates-v1.1.0.zip', 4)] },
    {
      assets: [
        asset('Hizz-1.0.0-macos.dmg', 20),
        asset('Hizz-1.0.0-linux-amd64.deb', 1),
        asset('SHA256SUMS', 50),
        asset('website-updates-v1.0.0.zip', 2),
      ],
    },
    { assets: [] },
  ];
  expect(countPackages(releases)).toEqual({ macos: 23, windows: 0, linux: 0 });
  expect(createSql(releases, new Date('2027-01-31T22:17:00Z'))).toContain("('2027-01', 'macos', 23, '2027-01-31')");
});
