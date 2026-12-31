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

// Signal in the noise: an S held steady while the static around it never
// repeats. static.jpg is the artwork, and everything on screen is cut from it.
// It is made of rows of small blocks, and each row moves on its own. ROWS has
// their heights, one hex digit each, so that no cut runs through a block.
const ROWS = "56656565565665666656565667667656567a57575666565757567566665665665545555765665665665666564656566566576867657554755866576567656656665656565574575665665566566656644466956675464656657";
const art = { src: "static.jpg", x: 506, y: 505, wide: 480, tall: 600 }; // the S inside it
const SIZE = 1024;
const rows = [];
for (let i = 0, y = 0; i < ROWS.length; i++) {
  const tall = parseInt(ROWS[i], 16);
  rows.push({ y, tall });
  y += tall;
}
const letter = (row) => row.y > 192 && row.y < 836;
const noise = rows.filter((row) => row.y < 170 || row.y > 880);
const some = (from, to) => from + Math.random() * (to - from);
const any = (list) => list[Math.floor(Math.random() * list.length)];

export function scene() {
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const picture = new Image();
  let lines = [], zoom = 1, left = 0, born = 0, slip = null, next = 0, timer;

  // One line on screen for each row of the artwork, and more static above and
  // below when the window is taller.
  const plan = () => {
    const dots = Math.min(2, devicePixelRatio || 1);
    const w = (canvas.width = Math.round(canvas.clientWidth * dots));
    const h = (canvas.height = Math.round(canvas.clientHeight * dots));
    const banner = h < w * 0.6; // no room for the name underneath
    zoom = Math.min((h * (banner ? 0.8 : 0.66)) / art.tall, (w * 0.86) / art.wide);
    left = w / 2 - art.x * zoom;
    const top = h * (banner ? 0.42 : 0.43) - art.y * zoom;
    const line = (y, tall, row) => ({
      y: Math.round(y), tall: Math.round(y + tall) - Math.round(y), row,
      from: some(205, 262), to: some(742, 800), // ragged, so the S has no box around it
      static: any(noise), at: some(0, SIZE), locks: some(250, 2000), side: some(-1, 1),
    });
    lines = rows.map((row) => line(top + row.y * zoom, row.tall * zoom, letter(row) ? row : null));
    const more = 6 * zoom;
    for (let y = top; y > 0; y -= more) lines.push(line(y - more, more));
    for (let y = top + SIZE * zoom; y < h; y += more) lines.push(line(y, more));
    lines = lines.filter((l) => l.tall > 0 && l.y < h && l.y + l.tall > 0);
  };

  const draw = () => {
    const to = canvas.getContext("2d"), now = performance.now(), age = now - born;
    // Every few seconds the tuning slips and a band of rows jumps sideways.
    if (!still && age > 3500 && now > next) {
      const first = some(200, 760);
      slip = { first, last: first + some(18, 90), by: some(18, 80) * (Math.random() < 0.5 ? -1 : 1), ends: now + some(120, 380) };
      next = now + some(1800, 5200);
    }
    if (slip && now > slip.ends) slip = null;
    for (const l of lines) {
      if (Math.random() < 0.3) { l.static = any(noise); l.at = some(0, SIZE); }
      else l.at = (l.at + some(-5, 5) + SIZE) % SIZE;
      for (let x = -l.at * zoom; x < canvas.width; x += SIZE * zoom)
        to.drawImage(picture, 0, l.static.y, SIZE, l.static.tall, x, l.y, SIZE * zoom, l.tall);
      if (!l.row) continue;
      // It tunes in row by row: each slides in from the side, then locks.
      const tuned = still ? 1 : Math.min(1, age / l.locks);
      if (Math.random() > tuned * 1.4) continue;
      let by = (1 - tuned) ** 2 * 420 * l.side;
      if (slip && l.row.y > slip.first && l.row.y < slip.last) by += slip.by * some(0.6, 1.1);
      else if (!still && Math.random() < 0.02) by += some(-7, 7);
      const wide = l.to - l.from;
      to.drawImage(picture, l.from, l.row.y, wide, l.row.tall, left + (l.from + by) * zoom, l.y, wide * zoom, l.tall);
      // A few of its blocks flicker.
      if (still || Math.random() > 0.12) continue;
      const block = some(14, 60), x = some(l.from, l.to - block), other = any(rows.filter((row) => Math.abs(row.y - l.row.y) < 9));
      to.drawImage(picture, x, other.y, block, other.tall, left + x * zoom, l.y, block * zoom, l.tall);
    }
  };
  const ready = () => picture.naturalWidth && canvas.clientWidth;
  const size = new ResizeObserver(() => {
    if (!ready()) return;
    plan();
    draw();
  });
  picture.onload = () => {
    born = performance.now();
    if (!ready()) return;
    plan();
    draw();
  };
  picture.src = art.src;
  size.observe(canvas);
  if (!still)
    timer = setInterval(() => {
      if (!canvas.isConnected) {
        clearInterval(timer);
        size.disconnect();
      } else if (!document.hidden && lines.length) draw();
    }, 80);
  return canvas;
}
