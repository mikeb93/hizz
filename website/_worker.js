// Counts downloads and installations and shows the numbers on the private page /stats. Runs on
// Cloudflare Pages, only for the addresses in _routes.json. Everything else, also updates of the
// app, never gets here.
//
// Only sums are stored: month, system and number. Nothing about the visitor is read or stored.
//
// The app from the website reports itself if its user has agreed, see src-tauri/src/statistics.rs:
//   POST /count/new/<system>     once per installation, also counts as active in this month
//   POST /count/active/<system>  once in every later month
// The answer is 204 if it was counted. After any other answer, the app tries again later.
//
// Settings of the Pages project:
//   DB              binding to the D1 database, its tables are created by scripts/website-downloads.mjs
//   STATS_PASSWORD  secret, opens /stats with any user name
//
// Without them, downloads still work. If the free requests of a day are used up, Cloudflare skips
// this file ("fail open", the default) and delivers the downloads itself.

const SYSTEMS = { macos: 'macOS', windows: 'Windows', linux: 'Linux' };
const PACKAGE = /^\/downloads\/[^/]+-(macos\.dmg|windows-x64-setup\.exe|linux-amd64\.deb)$/;
const REPORT = /^\/count\/(new|active)\/(macos|windows|linux)$/;

export default {
  async fetch(request, env, context) {
    const { pathname } = new URL(request.url);
    if (pathname === '/stats') return stats(request, env);
    const report = REPORT.exec(pathname);
    if (report && request.method === 'POST') return countApp(env, report[1], report[2]);

    const response = await env.ASSETS.fetch(request);
    const file = PACKAGE.exec(pathname)?.[1];
    if (file && request.method === 'GET' && response.ok && isStart(request)) {
      // Runs after the answer, so the download neither waits for it nor fails with it.
      context.waitUntil(count(env, file.split(/[-.]/)[0]));
    }
    return response;
  },
};

const currentMonth = () => new Date().toISOString().slice(0, 7);

async function countApp(env, kind, system) {
  const kinds = kind === 'new' ? ['new', 'active'] : ['active'];
  try {
    // One statement, so that either everything is counted or nothing.
    await env.DB.prepare(
      `INSERT INTO app_reports (month, kind, system, count) VALUES ${kinds.map(() => '(?, ?, ?, 1)').join(', ')}
       ON CONFLICT (month, kind, system) DO UPDATE SET count = count + 1`,
    )
      .bind(...kinds.flatMap((name) => [currentMonth(), name, system]))
      .run();
    return new Response(null, { status: 204 });
  } catch (error) {
    console.error('app not counted:', error.message);
    return new Response(null, { status: 503 });
  }
}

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
      .bind(currentMonth(), system)
      .run();
  } catch (error) {
    console.error('download not counted:', error.message);
  }
}

async function stats(request, env) {
  if (!(await isAllowed(request, env.STATS_PASSWORD))) {
    return page('Password needed', '<p>These numbers are private.</p>', 401, {
      'WWW-Authenticate': 'Basic realm="Statistics", charset="UTF-8"',
    });
  }
  try {
    const [website, github, app] = await env.DB.batch([
      env.DB.prepare('SELECT month, system, count FROM website_downloads'),
      env.DB.prepare('SELECT month, system, total, checked FROM github_downloads ORDER BY month'),
      env.DB.prepare('SELECT month, kind, system, count FROM app_reports'),
    ]);
    const now = new Date();
    return page(
      'Statistics',
      downloads(website.results, github.results, now) + installations(app.results, now),
    );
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

const monthName = (month, options) =>
  new Date(`${month}-01T00:00:00Z`).toLocaleDateString('en', { ...options, timeZone: 'UTC' });

/** Adds up the rows of a period ('2027-01', '2027' or '' for all) whose columns have these values. */
const sum = (rows, period, columns = {}) =>
  rows
    .filter(
      (row) =>
        row.month.startsWith(period) &&
        Object.entries(columns).every(([name, value]) => row[name] === value),
    )
    .reduce((total, row) => total + row.count, 0)
    .toLocaleString('en');

const tiles = (entries) =>
  `<dl>${entries.map(([label, number]) => `<div><dt>${label}</dt><dd>${number}</dd></div>`).join('')}</dl>`;

/** Tiles for this month, this year and everything. */
function periods(rows, now) {
  const month = now.toISOString().slice(0, 7);
  const year = month.slice(0, 4);
  return tiles([
    [monthName(month, { month: 'long' }), sum(rows, month)],
    [year, sum(rows, year)],
    ['Total', sum(rows, '')],
  ]);
}

/** Table with one line per month. `columns` maps the headings to the values a row must have. */
function table(rows, now, columns, hasTotal) {
  const all = { All: {}, ...columns };
  const line = (label, period) =>
    `<tr><th scope="row">${label}</th>${Object.values(all)
      .map((values) => `<td>${sum(rows, period, values)}</td>`)
      .join('')}</tr>`;
  const months = [...new Set([now.toISOString().slice(0, 7), ...rows.map((row) => row.month)])];
  const lines = months
    .sort()
    .reverse()
    .map((month) => line(monthName(month, { month: 'short', year: 'numeric' }), month));
  const head = ['Month', ...Object.keys(all)].map((label) => `<th scope="col">${label}</th>`);
  return `<div class="scroll"><table>
<thead><tr>${head.join('')}</tr></thead>
<tbody>${lines.join('')}</tbody>
${hasTotal ? `<tfoot>${line('Total', '')}</tfoot>` : ''}
</table></div>`;
}

const SYSTEM_COLUMNS = Object.fromEntries(
  Object.entries(SYSTEMS).map(([system, name]) => [name, { system }]),
);

function downloads(website, github, now) {
  const rows = [
    ...website.map((row) => ({ ...row, source: 'website' })),
    ...monthly(github).map((row) => ({ ...row, source: 'github' })),
  ];
  const sources = { Website: { source: 'website' }, GitHub: { source: 'github' } };
  const checked = github.map((row) => row.checked).sort().at(-1);
  const isOld = !checked || now - new Date(checked) > 3 * 86_400_000;
  const warning = '<b>Check the workflow “Website downloads”, GitHub may have paused it.</b>';
  return `<h2>Downloads</h2>
${periods(rows, now)}
${table(rows, now, { ...SYSTEM_COLUMNS, ...sources }, true)}
<p>Months in UTC. Updates of the app and the Mac App Store are not included.</p>
<p>Numbers from GitHub: ${checked ?? 'none yet'}. ${isOld ? warning : ''}</p>`;
}

function installations(rows, now) {
  const added = rows.filter((row) => row.kind === 'new');
  const active = rows.filter((row) => row.kind === 'active');
  const month = now.toISOString().slice(0, 7);
  const last = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - 1)).toISOString().slice(0, 7);
  return `<h2>New installations</h2>
${periods(added, now)}
${table(added, now, SYSTEM_COLUMNS, true)}
<h2>Active installations</h2>
${tiles([month, last].map((text) => [monthName(text, { month: 'long' }), sum(active, text)]))}
${table(active, now, SYSTEM_COLUMNS, false)}
<p>Only the app from the website, from version 1.1, and only if its user agreed. The real numbers are higher.</p>
<p>An installation is active in a month if it was started at least once, so the current month grows until it ends. There is no total, because the same installation is counted again every month.</p>`;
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
      h2 { margin-top: 44px; }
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
