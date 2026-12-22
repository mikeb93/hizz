// Example spectrogram that can be measured like in the app.
{
  const L = JSON.parse(document.getElementById('demo-texts').textContent);
  const SECONDS = 12,
    NYQUIST = 22050,
    FLOOR = -110;
  const MAPS = {
    inferno: [
      [0.000219, 0.001651, -0.019481],
      [0.106513, 0.563956, 3.932712],
      [11.602493, -3.972854, -15.942394],
      [-41.703996, 17.436399, 44.354145],
      [77.162936, -33.402359, -81.807309],
      [-71.319428, 32.626064, 73.20952],
      [25.131126, -12.242669, -23.070325],
    ],
    magma: [
      [-0.002136, -0.00075, -0.005386],
      [0.251661, 0.677523, 2.494027],
      [8.353717, -3.57772, 0.314468],
      [-27.668733, 14.264731, -13.649213],
      [52.17614, -27.943606, 12.944169],
      [-50.768525, 29.046583, 4.234153],
      [18.655705, -11.489774, -5.601962],
    ],
    viridis: [
      [0.277727, 0.005407, 0.3341],
      [0.105093, 1.404614, 1.38459],
      [-0.330862, 0.214848, 0.095095],
      [-4.63423, -5.799101, -19.332441],
      [6.22827, 14.179933, 56.690553],
      [4.776385, -13.745145, -65.353033],
      [-5.435456, 4.645853, 26.312435],
    ],
    grey: [
      [0, 0, 0],
      [1, 1, 1],
    ],
  };
  const colour = (map, v) =>
    [0, 1, 2].map((c) => {
      let sum = 0;
      for (let k = MAPS[map].length - 1; k >= 0; k--) sum = sum * v + MAPS[map][k][c];
      return Math.round(Math.min(1, Math.max(0, sum)) * 255);
    });
  const stage = document.getElementById('stage');
  const canvas = stage.querySelector('canvas');
  const svg = stage.querySelector('svg');
  const out = (id) => document.getElementById(id);
  let levels = null,
    width = 0,
    height = 0;
  let pointer = null;
  let points = [
    { x: 3.2 / SECONDS, y: 1 - 20000 / NYQUIST },
    { x: 9.2 / SECONDS, y: 1 - 16000 / NYQUIST },
  ];

  for (const swatch of document.querySelectorAll('.maps i')) {
    const stops = [0, 0.2, 0.4, 0.6, 0.8, 1].map((v) => `rgb(${colour(swatch.dataset.map, v)})`);
    swatch.style.background = `linear-gradient(90deg,${stops})`;
  }

  const number = (v, digits, signed) =>
    new Intl.NumberFormat(L.locale, {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
      signDisplay: signed ? 'exceptZero' : 'auto',
    })
      .format(v)
      .replace('-', '−');
  function measure(p) {
    const x = Math.min(width - 1, Math.floor(p.x * width)),
      y = Math.min(height - 1, Math.floor(p.y * height));
    return {
      s: p.x * SECONDS,
      f: ((1 - p.y) * NYQUIST) / 1000,
      db: FLOOR - (FLOOR * levels[y * width + x]) / 255,
    };
  }
  function show(id, values) {
    const el = out(id);
    el.replaceChildren(
      ...(values ?? ['–']).flatMap((text) => [
        Object.assign(document.createElement('span'), { textContent: text }),
        ' ',
      ]),
    );
  }
  const reading = (m) => [`${number(m.s, 2)} s`, `${number(m.f, 2)} kHz`, `${number(m.db, 1)} dBFS`];

  function paint(map) {
    const table = Array.from({ length: 256 }, (_, v) => colour(map, v / 255));
    const image = new ImageData(width, height);
    for (let i = 0; i < levels.length; i++) {
      const c = table[levels[i]];
      image.data.set([c[0], c[1], c[2], 255], i * 4);
    }
    canvas.getContext('2d').putImageData(image, 0, 0);
  }

  function update() {
    if (!levels) return;
    stage.querySelectorAll('.pin').forEach((pin) => pin.remove());
    points.forEach((p, i) => {
      const pin = document.createElement('div');
      pin.className = 'pin';
      pin.style.left = `${p.x * 100}%`;
      pin.style.top = `${p.y * 100}%`;
      pin.append(Object.assign(document.createElement('b'), { textContent: 'AB'[i] }));
      stage.append(pin);
    });
    const line = (cls, x1, y1, x2, y2) =>
      `<line class="${cls}" x1="${x1 * 100}%" y1="${y1 * 100}%" x2="${x2 * 100}%" y2="${y2 * 100}%"/>`;
    svg.innerHTML =
      (points.length === 2 ? line('link', points[0].x, points[0].y, points[1].x, points[1].y) : '') +
      (pointer
        ? `<g class="cross">${line('', pointer.x, 0, pointer.x, 1)}${line('', 0, pointer.y, 1, pointer.y)}</g>`
        : '');
    const [a, b] = points.map(measure);
    show('read-pointer', pointer && reading(measure(pointer)));
    show('read-a', a && reading(a));
    show('read-b', b && reading(b));
    show(
      'read-diff',
      a &&
        b && [
          `${number(b.s - a.s, 2, true)} s`,
          `${number(b.f - a.f, 2, true)} kHz`,
          `${number(b.db - a.db, 1, true)} dB`,
        ],
    );
  }

  const position = (event) => {
    const box = stage.getBoundingClientRect();
    const clamp = (v) => Math.min(0.9999, Math.max(0, v));
    return {
      x: clamp((event.clientX - box.left) / box.width),
      y: clamp((event.clientY - box.top) / box.height),
    };
  };
  const pin = () => {
    points = points.length === 2 ? [pointer] : [...points, pointer];
  };
  stage.addEventListener('pointermove', (e) => {
    pointer = position(e);
    update();
  });
  stage.addEventListener('pointerleave', () => {
    pointer = null;
    update();
  });
  stage.addEventListener('click', (e) => {
    pointer = position(e);
    pin();
    update();
  });
  stage.addEventListener('keydown', (e) => {
    const step = { ArrowLeft: [-0.01, 0], ArrowRight: [0.01, 0], ArrowUp: [0, -0.02], ArrowDown: [0, 0.02] }[
      e.key
    ];
    if (!step && e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    pointer ??= { x: 0.5, y: 0.5 };
    if (step)
      pointer = {
        x: Math.min(0.9999, Math.max(0, pointer.x + step[0])),
        y: Math.min(0.9999, Math.max(0, pointer.y + step[1])),
      };
    else pin();
    update();
  });
  stage.addEventListener('blur', () => {
    pointer = null;
    update();
  });
  document.querySelector('.maps').addEventListener('change', (e) => levels && paint(e.target.value));

  const picture = new Image();
  picture.onload = () => {
    width = canvas.width = picture.naturalWidth;
    height = canvas.height = picture.naturalHeight;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    context.drawImage(picture, 0, 0);
    const data = context.getImageData(0, 0, width, height).data;
    levels = new Uint8Array(width * height);
    for (let i = 0; i < levels.length; i++) levels[i] = data[i * 4];
    paint(document.querySelector('.maps :checked').value);
    update();
  };
  picture.src = window.HIZZ_DEMO;
}
