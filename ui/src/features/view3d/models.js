// Detailed models of components in the 3D view: their files are asked for by name, read by the core in
// a worker, and kept as meshes while the view is open. A board with the same part a hundred times has
// one mesh for it here; `compose` puts copies where the core says.

import { startJob } from '../../jobs.js';
import { modelText } from '../../kicad/index.js';
import { bytes } from './scene.js';

/** Text read in one go; more would keep the picture waiting for the first of them. */
const AT_ONCE = 12e6;
/** Triangles of all models together that the view shows. */
const MOST = 5e6;
/** Materials the program of the graphics card has room for, those of the core included. */
export const MATERIALS = 160;
/** The greys and the gold of KiCad's own models for pins. */
const METAL = [[210, 209, 199], [219, 188, 126]];

/** File -> { points, normals, colors, triangles, palette, size, skipped }, or { problem }. */
let meshes = new Map();
let loading = null;
/** Goes up with every model that came in. */
export let version = 0;

export const modelOf = (file) => meshes.get(file) || null;
export const isLoading = () => !!loading;

/** The boxes of the models that are there, for the core; without the largest when it is all too much. */
export function sizes(used = null) {
  const list = [...meshes].filter(([, m]) => m.size);
  const left = new Set();
  if (used) {
    const cost = list.map(([file, m]) => [file, (used.get(file) || 0) * m.triangles.length / 3]).sort((a, b) => b[1] - a[1]);
    let all = cost.reduce((n, c) => n + c[1], 0);
    for (const [file, n] of cost) { if (all <= MOST) break; left.add(file); all -= n; }
  }
  return { sizes: Object.fromEntries(list.filter(([file]) => !left.has(file)).map(([file, m]) => [file, m.size])), left: [...left] };
}

function decode(m) {
  return {
    points: new Float32Array(bytes(m.points).buffer), normals: new Int8Array(bytes(m.normals).buffer), colors: bytes(m.colors),
    triangles: new Uint32Array(bytes(m.triangles).buffer), palette: m.palette, size: m.size, skipped: m.skipped,
  };
}

/** Get what is missing of `files`; `changed()` is called each time some have come in. */
export async function load(files, changed) {
  if (loading) { loading.files = files; loading.again = true; return; }
  const mine = loading = { files, again: false };
  try {
    do {
      mine.again = false;
      const missing = mine.files.filter((f) => !meshes.has(f));
      while (missing.length && !mine.again && loading === mine) {
        const texts = {};
        for (let size = 0; missing.length && size < AT_ONCE;) {
          const file = missing.shift();
          let text = null;
          try { text = await modelText(file); } catch (err) { meshes.set(file, { problem: String(err?.message || err) }); continue; }
          if (text === null) { meshes.set(file, { problem: 'missing' }); continue; }
          texts[file] = text;
          size += text.length;
        }
        if (Object.keys(texts).length) {
          const { result } = await startJob('solid.models', { files: texts }).done;
          for (const [file, m] of Object.entries(result?.models || {})) meshes.set(file, m.error ? { problem: m.error } : m.size ? decode(m) : { problem: 'It has nothing in it.' });
        }
        if (loading !== mine) return;
        version++;
        changed();
      }
    } while (mine.again && loading === mine);
  } finally {
    if (loading === mine) { loading = null; changed(); }
  }
}

/** Ask once more for what was not there: another folder was chosen, or a file added. */
export function retry(file = null) {
  for (const [f, m] of [...meshes]) if (f === file || (!file && m.problem)) meshes.delete(f);
  version++;
}

export function forget() {
  meshes = new Map();
  loading = null;
  version++;
}

const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

/** The number of a colour in `materials`, which grows by it while there is room; else of the nearest. */
function material([r, g, b], materials, from) {
  const far = (c) => (c[0] - r) ** 2 + (c[1] - g) ** 2 + (c[2] - b) ** 2;
  let best = -1;
  for (let i = from; i < materials.length; i++) if (best < 0 || far(materials[i].color) < far(materials[best].color)) best = i;
  // Nobody can tell colours this close apart.
  if (best >= 0 && (far(materials[best].color) < 27 || materials.length >= MATERIALS)) return best;
  materials.push({ color: [r, g, b], metal: METAL.some((m) => far(m) < 300) });
  return materials.length - 1;
}

/**
 * The simple bodies in `mesh` and the models of `parts`, as one mesh. Every part gets its range of
 * `points` and `triangles` in it. `materials`, the list of the core, gets the colours of the models.
 */
export function compose(mesh, parts, materials, of = modelOf) {
  const from = materials.length;
  const placed = [];
  let [points, triangles] = [mesh.points.length / 3, mesh.triangles.length / 3];
  for (const p of parts) {
    if (!p.models) continue;
    p.points = [points, points];
    p.triangles = [triangles, triangles];
    for (const { file, at } of p.models) {
      const m = of(file);
      if (!m?.points) continue;
      placed.push({ m, at, points, triangles });
      p.points[1] = points += m.points.length / 3;
      p.triangles[1] = triangles += m.triangles.length / 3;
    }
  }
  const out = { points: new Float32Array(points * 3), looks: new Uint8Array(points * 4), triangles: new Uint32Array(triangles * 3) };
  out.points.set(mesh.points);
  out.looks.set(mesh.looks);
  out.triangles.set(mesh.triangles);
  const numbers = new Map();
  for (const { m, at, points: first, triangles: start } of placed) {
    const [x, y, z, o] = [0, 3, 6, 9].map((i) => at.slice(i, i + 3));
    // Normals of something stretched or mirrored do not turn with its axes.
    const mirrored = dot(cross(x, y), z) < 0, sign = mirrored ? -1 : 1;
    const [a, b, c] = [cross(y, z), cross(z, x), cross(x, y)];
    if (!numbers.has(m)) numbers.set(m, m.palette.map((color) => material(color, materials, from)));
    const number = numbers.get(m);
    for (let i = 0; i < m.colors.length; i++) {
      const px = m.points[i * 3], py = m.points[i * 3 + 1], pz = m.points[i * 3 + 2];
      const nx = m.normals[i * 3] * sign, ny = m.normals[i * 3 + 1] * sign, nz = m.normals[i * 3 + 2] * sign;
      const u = nx * a[0] + ny * b[0] + nz * c[0], v = nx * a[1] + ny * b[1] + nz * c[1], w = nx * a[2] + ny * b[2] + nz * c[2];
      const to = 127 / (Math.sqrt(u * u + v * v + w * w) || 1), p = (first + i) * 3, l = (first + i) * 4;
      for (let k = 0; k < 3; k++) out.points[p + k] = px * x[k] + py * y[k] + pz * z[k] + o[k];
      out.looks[l] = Math.round(u * to);
      out.looks[l + 1] = Math.round(v * to);
      out.looks[l + 2] = Math.round(w * to);
      out.looks[l + 3] = number[m.colors[i]] ?? 0;
    }
    for (let i = 0; i < m.triangles.length; i++) {
      // Seen in a mirror the corners run the other way round.
      const j = mirrored && i % 3 ? i + (i % 3 === 1 ? 1 : -1) : i;
      out.triangles[start * 3 + i] = m.triangles[j] + first;
    }
  }
  return out;
}
