// Drawings: the sign-in scene, avatars made from a public key, and icons.

const NS = "http://www.w3.org/2000/svg";

export function svg(markup, box, size = "") {
  const t = document.createElement("template");
  t.innerHTML = `<svg xmlns="${NS}" viewBox="${box}" ${size} aria-hidden="true">${markup}</svg>`;
  return t.content.firstChild;
}

const NEONS = ["#ff4aa2", "#38e8f0", "#ffd84d", "#ff8a4d", "#b98cff", "#f6eeff", "#7d9bff"];

// Every key gets its own sigil, so nobody's picture has to be fetched from a
// server that would see your IP address. Agents' are drawn in negative.
export function avatar(id, size, bot = false) {
  let h = 2166136261;
  for (const c of String(id)) h = Math.imul(h ^ c.charCodeAt(0), 16777619) >>> 0;
  const next = () => (h = (Math.imul(h ^ (h >>> 15), 2246822519) + 0x9e3779b9) >>> 0) >>> 7;
  const colour = NEONS[next() % NEONS.length];
  let d = "";
  for (let y = 0; y < 8; y++)
    for (let x = 0; x < 4; x++)
      if (next() % 100 < 34 + x * 11) d += `M${x + 1} ${y + 1}h1v1h-1zM${8 - x} ${y + 1}h1v1h-1z`;
  const el = svg(
    `<path fill="${bot ? colour : "#15131a"}" d="M0 0h10v10H0z"/><path fill="${bot ? "#000" : colour}" d="${d}"/>`,
    "0 0 10 10",
    `width="${size}" height="${size}" shape-rendering="crispEdges"`,
  );
  el.setAttribute("class", "avatar");
  return el;
}

const PATHS = {
  search: '<circle cx="8" cy="8" r="5.500"/><path d="m12.500 12.500 4 4"/>',
  plus: '<path d="M9 3v12M3 9h12"/>',
  send: '<path d="M9 15V3.500M4 8.200l5-4.900 5 4.900"/>',
  back: '<path d="M11 3 5 9l6 6"/>',
  down: '<path d="m4 7 5 5 5-5"/>',
  close: '<path d="m4 4 10 10M14 4 4 14"/>',
  reply: '<path d="M7 4 3 8l4 4M3 8h7a5 5 0 0 1 5 5v1"/>',
  trash: '<path d="M3 5h12M7 5V3h4v2M5 5l.7 10h6.600L13 5"/>',
  check: '<path d="m4 9.500 3.400 3.400L14 6"/>',
  phone: '<rect x="5" y="2" width="8" height="14" rx="2"/><path d="M8.500 13.500h1"/>',
  stop: '<rect x="5" y="5" width="8" height="8" rx="1.500" fill="currentColor"/>',
  info: '<circle cx="9" cy="9" r="6.500"/><path d="M9 8.500V12M9 5.900v.1"/>',
};
export const icon = (name, size = 18) =>
  svg(PATHS[name], "0 0 18 18", `width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="1.800" stroke-linecap="square"`);

// Signal in the noise: an S, which is also one cycle of a wave, held steady
// while the static around it never repeats. Its edges break up into the static.
const FADE = [[255, 216, 77], [255, 138, 77], [255, 74, 162], [168, 85, 247], [56, 232, 240]];
const neon = (t) => {
  const at = Math.min(0.9999, Math.max(0, t)) * (FADE.length - 1), i = Math.floor(at);
  return FADE[i].map((from, k) => from + (FADE[i + 1][k] - from) * (at - i));
};

export function scene() {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const born = performance.now();
  let plate, grain, w, h, top, tall, timer;

  const plan = () => {
    w = Math.max(60, Math.round(canvas.clientWidth / 4));
    h = Math.max(40, Math.round(canvas.clientHeight / 4));
    canvas.width = w;
    canvas.height = h;
    const c = new OffscreenCanvas(w, h).getContext("2d");
    const wide = h > w * 0.5; // room for the name underneath
    tall = wide ? Math.min(h * 0.66, w * 0.86) : h * 0.7;
    const r = tall * 0.21, x = w / 2, y = h * 0.41;
    top = y - tall / 2;
    c.fillRect(0, 0, w, h);
    c.lineCap = "butt";
    // Wide and faint to narrow and full: brightness is how sure the signal is.
    for (const [spread, tone] of [[1.9, 26], [1.65, 52], [1.42, 96], [1.24, 150], [1.1, 205], [1, 255]]) {
      c.strokeStyle = `rgb(${tone},${tone},${tone})`;
      c.lineWidth = tall * 0.16 * spread;
      c.beginPath();
      c.arc(x, y - r, r, -0.2, Math.PI / 2, true);
      c.arc(x, y + r, r, -Math.PI / 2, Math.PI - 0.2);
      c.stroke();
    }
    plate = c.getImageData(0, 0, w, h).data;
    grain = Float32Array.from({ length: w * h }, Math.random);
  };
  const draw = () => {
    const out = canvas.getContext("2d"), image = out.createImageData(w, h);
    // It tunes in over the first moments.
    const tuned = still ? 1 : Math.min(1, (performance.now() - born) / 1800) ** 2;
    for (let i = 0, n = 0, y = 0; y < h; y++) {
      const colour = neon((y - top) / tall);
      const quiet = Math.min(1, Math.max(0, (0.84 - y / h) * 8)); // clear air for the name
      for (let x = 0; x < w; x++, i += 4, n++) {
        const signal = (plate[i] / 255) * tuned;
        image.data[i + 3] = 255;
        if (grain[n] < signal) image.data.set(colour, i);
        else if (Math.random() < 0.3 * quiet * Math.min(1, (1 - x / w) * 2.2)) {
          const grey = 30 + Math.random() * 85;
          image.data.set([grey, grey * 0.94, grey * 1.08], i);
        }
      }
    }
    out.putImageData(image, 0, 0);
  };
  const size = new ResizeObserver(() => {
    if (!canvas.clientWidth) return;
    plan();
    draw();
  });
  size.observe(canvas);
  if (!still)
    timer = setInterval(() => {
      if (!canvas.isConnected) {
        clearInterval(timer);
        size.disconnect();
      } else if (!document.hidden && plate) draw();
    }, 90);
  return canvas;
}
