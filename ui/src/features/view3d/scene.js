// The shapes the core sends: from base64 to numbers, and what lies under a line of sight.

/** Bytes of a base64 text. Boards have megabytes of them, hence not one call for every letter. */
export function bytes(text) {
  if (Uint8Array.fromBase64) return Uint8Array.fromBase64(text);
  const raw = atob(text);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

/**
 * A mesh as the graphics card takes it: `points` (three numbers each), `looks` (direction and
 * material, four bytes each) and `triangles` (three indices each).
 */
export function decode(mesh) {
  const normals = bytes(mesh.normals), materials = bytes(mesh.materials);
  const looks = new Uint8Array(materials.length * 4);
  for (let i = 0; i < materials.length; i++) {
    looks[i * 4] = normals[i * 3];
    looks[i * 4 + 1] = normals[i * 3 + 1];
    looks[i * 4 + 2] = normals[i * 3 + 2];
    looks[i * 4 + 3] = materials[i];
  }
  return { points: new Float32Array(bytes(mesh.points).buffer), looks, triangles: new Uint32Array(bytes(mesh.triangles).buffer) };
}

/** The box around points `from` to `to` of a mesh. */
export function boxOf(points, from = 0, to = points.length / 3) {
  const box = [[Infinity, Infinity, Infinity], [-Infinity, -Infinity, -Infinity]];
  for (let i = from * 3; i < to * 3; i++) {
    const k = i % 3;
    if (points[i] < box[0][k]) box[0][k] = points[i];
    if (points[i] > box[1][k]) box[1][k] = points[i];
  }
  return box;
}
export const around = (a, b) => [a[0].map((v, k) => Math.min(v, b[0][k])), a[1].map((v, k) => Math.max(v, b[1][k]))];

/** How far along the ray a box begins, or null when the ray misses it. */
function enters({ from, dir }, box) {
  let near = 0, far = Infinity;
  for (let k = 0; k < 3; k++) {
    if (Math.abs(dir[k]) < 1e-12) {
      if (from[k] < box[0][k] || from[k] > box[1][k]) return null;
      continue;
    }
    const a = (box[0][k] - from[k]) / dir[k], b = (box[1][k] - from[k]) / dir[k];
    near = Math.max(near, Math.min(a, b));
    far = Math.min(far, Math.max(a, b));
  }
  return near <= far ? near : null;
}

function hits({ from, dir }, points, a, b, c) {
  const p = (i, k) => points[i * 3 + k];
  const e = [0, 1, 2].map((k) => p(b, k) - p(a, k)), f = [0, 1, 2].map((k) => p(c, k) - p(a, k));
  const q = [dir[1] * f[2] - dir[2] * f[1], dir[2] * f[0] - dir[0] * f[2], dir[0] * f[1] - dir[1] * f[0]];
  const det = e[0] * q[0] + e[1] * q[1] + e[2] * q[2];
  if (Math.abs(det) < 1e-12) return null;
  const s = [0, 1, 2].map((k) => from[k] - p(a, k));
  const u = (s[0] * q[0] + s[1] * q[1] + s[2] * q[2]) / det;
  if (u < 0 || u > 1) return null;
  const r = [s[1] * e[2] - s[2] * e[1], s[2] * e[0] - s[0] * e[2], s[0] * e[1] - s[1] * e[0]];
  const v = (dir[0] * r[0] + dir[1] * r[1] + dir[2] * r[2]) / det;
  if (v < 0 || u + v > 1) return null;
  const t = (f[0] * r[0] + f[1] * r[1] + f[2] * r[2]) / det;
  return t > 0 ? t : null;
}

const inside = (x, y, ring) => {
  let odd = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [ax, ay] = ring[i], [bx, by] = ring[j];
    if (ay > y !== by > y && x < ax + ((y - ay) * (bx - ax)) / (by - ay)) odd = !odd;
  }
  return odd;
};

/**
 * What the ray meets first: { part, at } with `part` null for the board itself, or null. `board` is
 * { thickness, outline, cutouts } in board coordinates (y down), or null when it is not shown.
 */
export function pick(ray, parts, mesh, board) {
  let best = null;
  const at = (t) => ray.from.map((v, k) => v + ray.dir[k] * t);
  if (board && Math.abs(ray.dir[2]) > 1e-9) {
    for (const z of [0, board.thickness]) {
      const t = (z - ray.from[2]) / ray.dir[2];
      if (t <= 0 || (best && t >= best.t)) continue;
      const [x, y] = at(t);
      if (inside(x, -y, board.outline) && !board.cutouts.some((c) => inside(x, -y, c))) best = { t, part: null };
    }
  }
  for (const part of mesh ? parts : []) {
    const near = enters(ray, part.box);
    if (near === null || (best && near >= best.t)) continue;
    for (let i = part.triangles[0]; i < part.triangles[1]; i++) {
      const t = hits(ray, mesh.points, mesh.triangles[i * 3], mesh.triangles[i * 3 + 1], mesh.triangles[i * 3 + 2]);
      if (t !== null && (!best || t < best.t)) best = { t, part };
    }
  }
  return best && { part: best.part, at: at(best.t) };
}
