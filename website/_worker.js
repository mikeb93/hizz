// Counts downloads and shows the numbers on the private page /stats. Runs on Cloudflare Pages,
// only for the addresses in _routes.json. Everything else, also updates of the app, never gets here.
//
// Only sums are stored: month, system and number. Nothing about the visitor is read or stored.
//
// Settings of the Pages project:
//   DB              binding to the D1 database, its tables are created by scripts/website-downloads.mjs
//   STATS_PASSWORD  secret, opens /stats with any user name
//
// Without them, downloads still work. If the free requests of a day are used up, Cloudflare skips
// this file ("fail open", the default) and delivers the downloads itself.

const SYSTEMS = { macos: 'macOS', windows: 'Windows', linux: 'Linux' };
const PACKAGE = /^\/downloads\/[^/]+-(macos\.dmg|windows-x64-setup\.exe|linux-amd64\.deb)$/;

export default {
  async fetch(request, env, context) {
    const { pathname } = new URL(request.url);
    if (pathname === '/stats') return stats(request, env);

    const response = await env.ASSETS.fetch(request);
    const file = PACKAGE.exec(pathname)?.[1];
    if (file && request.method === 'GET' && response.ok && isStart(request)) {
      // Runs after the answer, so the download neither waits for it nor fails with it.
      context.waitUntil(count(env, file.split(/[-.]/)[0]));
    }
    return response;
  },
};

/** Download managers load a file in parts. Only the first one counts. */
function isStart(request) {
  const range = request.headers.get('Range');
  return !range || range.startsWith('bytes=0-');
}

async function count(env, system) {
  try {
    await env.DB.prepare(
      `INSERT INTO website_downloads (month, system, count) VALUES (?, ?, 1)
       ON CONFLICT (month, system) DO UPDATE SET count = count + 1`,
    )
      .bind(new Date().toISOString().slice(0, 7), system)
      .run();
  } catch (error) {
    console.error('download not counted:', error.message);
  }
}

async function stats(request, env) {
  if (!(await isAllowed(request, env.STATS_PASSWORD))) {
    return page('Password needed', '<p>These numbers are private.</p>', 401, {
      'WWW-Authenticate': 'Basic realm="Downloads", charset="UTF-8"',
    });
  }
  try {
    const [website, github] = await env.DB.batch([
      env.DB.prepare('SELECT month, system, count FROM website_downloads'),
      env.DB.prepare('SELECT month, system, total, checked FROM github_downloads ORDER BY month'),
    ]);
    return page('Downloads', overview(website.results, github.results, new Date()));
  } catch (error) {
    console.error('no numbers:', error.message);
    return page(
      'No numbers yet',
      '<p>The database is missing or empty. Run the workflow “Website downloads” once.</p>',
      503,
    );
  }
}

async function isAllowed(request, password) {
  const [scheme, value] = (request.headers.get('Authorization') ?? '').split(' ');
  if (!password || scheme !== 'Basic' || !value) return false;
  let given;
  try {
    given = new TextDecoder().decode(Uint8Array.from(atob(value), (c) => c.charCodeAt(0)));
  } catch {
    return false;
  }
  // Comparing hashes does not reveal through its duration how much of the password is right.
  const hash = async (text) =>
    String(new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text))));
  return (await hash(given.slice(given.indexOf(':') + 1))) === (await hash(password));
}

/** GitHub only knows totals, so a month is the difference to the month before. */
function monthly(github) {
  const last = {};
  return github.map(({ month, system, total }) => {
    const count = Math.max(0, total - (last[system] ?? 0));
    last[system] = total;
    return { month, system, count };
  });
}

function overview(website, github, now) {
  const rows = [
    ...website.map((row) => ({ ...row, source: 'website' })),
    ...monthly(github).map((row) => ({ ...row, source: 'github' })),
  ];
  const sum = (period, key, value) =>
    rows
      .filter((row) => row.month.startsWith(period) && (!key || row[key] === value))
      .reduce((total, row) => total + row.count, 0)
      .toLocaleString('en');
  const month = now.toISOString().slice(0, 7);
  const year = month.slice(0, 4);
  const name = (text, options) =>
    new Date(`${text}-01T00:00:00Z`).toLocaleDateString('en', { ...options, timeZone: 'UTC' });

  const tiles = [
    [name(month, { month: 'long' }), month],
    [year, year],
    ['Total', ''],
  ].map(([label, period]) => `<div><dt>${label}</dt><dd>${sum(period)}</dd></div>`);

  const line = (label, period) => {
    const cells = [
      sum(period),
      ...Object.keys(SYSTEMS).map((system) => sum(period, 'system', system)),
      sum(period, 'source', 'website'),
      sum(period, 'source', 'github'),
    ];
    return `<tr><th scope="row">${label}</th>${cells.map((cell) => `<td>${cell}</td>`).join('')}</tr>`;
  };
  const months = [...new Set([month, ...rows.map((row) => row.month)])].sort().reverse();
  const head = ['Month', 'All', ...Object.values(SYSTEMS), 'Website', 'GitHub'];

  const checked = github.map((row) => row.checked).sort().at(-1);
  const isOld = !checked || now - new Date(checked) > 3 * 86_400_000;
  const warning = '<b>Check the workflow “Website downloads”, GitHub may have paused it.</b>';
  return `<dl>${tiles.join('')}</dl>
<div class="scroll"><table>
<thead><tr>${head.map((label) => `<th scope="col">${label}</th>`).join('')}</tr></thead>
<tbody>${months.map((text) => line(name(text, { month: 'short', year: 'numeric' }), text)).join('')}</tbody>
<tfoot>${line('Total', '')}</tfoot>
</table></div>
<p>Months in UTC. Updates of the app and the Mac App Store are not included.</p>
<p>Numbers from GitHub: ${checked ?? 'none yet'}. ${isOld ? warning : ''}</p>`;
}

function page(title, content, status = 200, headers = {}) {
  const html = `<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <title>${title}, Hizz</title>
    <meta name="viewport" content="width=device-width,initial-scale=1" />
    <link rel="icon" href="/icon.png" />
    <link rel="stylesheet" href="/style.css" />
    <style>
      main { padding-block: 12px 60px; font-variant-numeric: tabular-nums; }
      dl { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; margin: 28px 0; }
      dl div { background: var(--ink); color: #fff; border-radius: 18px; padding: 16px 20px; }
      dd { margin: 0; font-size: clamp(1.6rem, 6vw, 3.4rem); font-weight: 800; line-height: 1.2; }
      .scroll { overflow-x: auto; margin-bottom: 24px; }
      table { width: 100%; border-collapse: collapse; }
      th, td { padding: 10px 12px; text-align: right; white-space: nowrap; }
      th:first-child { text-align: left; padding-left: 0; }
      tbody tr, tfoot tr { border-top: 1px solid #1d0c3640; }
      tfoot, td:nth-child(2) { font-weight: 800; }
    </style>
  </head>
  <body>
    <header class="wrap">
      <a class="brand" href="/"><img src="/icon.png" width="44" height="44" alt="" />Hizz</a>
    </header>
    <main class="wrap">
      <h1>${title}</h1>
      ${content}
    </main>
  </body>
</html>`;
  return new Response(html, {
    status,
    headers: {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
      'Content-Security-Policy':
        "default-src 'none'; img-src 'self'; font-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'",
      'X-Robots-Tag': 'noindex',
      ...headers,
    },
  });
}
