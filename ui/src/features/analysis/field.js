// The voltage in the copper as `sim.run` gives it (LayerField in crates/electura-sim), made into
// numbers for every point, and into a picture. Nothing here knows about the page.

/** What the map can show. `at` is the array with it for every corner. */
export const QUANTITIES = {
  lost: { label: 'Voltage', unit: 'V', at: 'lost' },
  density: { label: 'Current', unit: 'A/mm²', at: 'density' },
  loss: { label: 'Loss', unit: 'W/mm²', at: 'loss' },
};

/** Unpack one layer. `sign` is -1 for a net that takes current back: there the voltage rises. */
export function unpack(field, step, sign = 1) {
  const count = field.volts.length;
  const x = new Float64Array(count), y = new Float64Array(count), lost = new Float64Array(count);
  let px = 0, py = 0;
  for (let i = 0; i < count; i++) {
    px += field.points[2 * i];
    py += field.points[2 * i + 1];
    x[i] = px / 1000;
    y[i] = py / 1000;
    lost[i] = field.volts[i] === null ? NaN : -sign * field.volts[i] * step;
  }
  let triangles = 0;
  for (let i = 0; i < field.fans.length; i += field.fans[i] + 2) triangles += field.fans[i] - 1;
  const corners = new Int32Array(triangles * 3);
  let node = 0, t = 0;
  for (let i = 0; i < field.fans.length;) {
    const rim = field.fans[i++];
    const middle = (node += field.fans[i++]);
    let last = (node += field.fans[i++]);
    for (let k = 1; k < rim; k++) {
      const next = (node += field.fans[i++]);
      corners.set([last, next, middle], 3 * t++);
      last = next;
    }
  }
  const out = {
    layer: field.layer, thickness: field.thickness, sheet: field.sheet, x, y, lost, corners,
    copper: field.copper, shared: new Map(field.shared.map(([n, a, b]) => [n, [a / 1000, b / 1000]])),
  };
  // Current is even across a triangle. At a corner it is the mean of the triangles around it, so that
  // the picture does not show the mesh.
  const weight = new Float64Array(count);
  out.density = new Float64Array(count);
  out.loss = new Float64Array(count);
  for (let n = 0; n < triangles; n++) {
    const f = flow(out, n);
    if (Number.isNaN(f.density)) continue;
    for (let k = 0; k < 3; k++) {
      const c = corners[3 * n + k];
      weight[c] += f.area;
      out.density[c] += f.area * f.density;
      out.loss[c] += f.area * f.loss;
    }
  }
  for (let i = 0; i < count; i++) {
    out.density[i] /= weight[i];
    out.loss[i] /= weight[i];
  }
  out.weight = weight;
  return out;
}

/** Current density in A/mm² and loss in W/mm² of a triangle. */
export function flow(f, n) {
  const [gx, gy, , area] = plane(f, n, f.lost);
  const slope = Math.hypot(gx, gy);
  return { density: (f.sheet * slope) / f.thickness, loss: f.sheet * slope * slope, area: Math.abs(area) / 2 };
}

/** The plane through the values at the corners of a triangle: value = a x + b y + c. */
function plane(f, n, values) {
  const i = f.corners[3 * n], j = f.corners[3 * n + 1], k = f.corners[3 * n + 2];
  const ux = f.x[j] - f.x[i], uy = f.y[j] - f.y[i], vx = f.x[k] - f.x[i], vy = f.y[k] - f.y[i];
  const area = ux * vy - uy * vx;
  const p = values[j] - values[i], q = values[k] - values[i];
  const a = (p * vy - q * uy) / area, b = (q * ux - p * vx) / area;
  return [a, b, values[i] - a * f.x[i] - b * f.y[i], area];
}

export const valueAt = (f, n, values, x, y) => { const [a, b, c] = plane(f, n, values); return a * x + b * y + c; };

/**
 * Which triangle each pixel is in: its number + 1, or 0. `view` = { x, y, k }: the corner of the
 * picture in mm, and pixels per mm.
 */
export function raster(f, view, width, height) {
  const out = new Int32Array(width * height);
  const { corners } = f;
  for (let n = 0; n < corners.length / 3; n++) {
    const p = [0, 1, 2].map((k) => (f.x[corners[3 * n + k]] - view.x) * view.k - 0.5);
    const q = [0, 1, 2].map((k) => (f.y[corners[3 * n + k]] - view.y) * view.k - 0.5);
    const top = Math.max(0, Math.ceil(Math.min(q[0], q[1], q[2])));
    const bottom = Math.min(height - 1, Math.floor(Math.max(q[0], q[1], q[2])));
    if (top > bottom || Math.min(p[0], p[1], p[2]) > width || Math.max(p[0], p[1], p[2]) < 0) continue;
    const mine = f.shared.get(n);
    for (let row = top; row <= bottom; row++) {
      let from = Infinity, to = -Infinity;
      for (let e = 0; e < 3; e++) {
        const g = (e + 1) % 3;
        if (Math.min(q[e], q[g]) > row || Math.max(q[e], q[g]) < row) continue;
        const ends = q[e] === q[g] ? [p[e], p[g]] : [p[e] + ((p[g] - p[e]) * (row - q[e])) / (q[g] - q[e])];
        from = Math.min(from, ...ends);
        to = Math.max(to, ...ends);
      }
      for (let col = Math.max(0, Math.ceil(from)); col <= Math.min(width - 1, Math.floor(to)); col++) {
        const at = row * width + col;
        // Of two pieces of copper in one triangle, the one that is closer.
        const other = mine && out[at] && f.shared.get(out[at] - 1);
        if (other) {
          const x = view.x + (col + 0.5) / view.k, y = view.y + (row + 0.5) / view.k;
          if (Math.hypot(x - other[0], y - other[1]) < Math.hypot(x - mine[0], y - mine[1])) continue;
        }
        out[at] = n + 1;
      }
    }
  }
  return out;
}

const NONE = 255;

/**
 * Paint a raster in bands: `palette` has one colour more than there are `levels`. A line runs where
 * one band meets the next in the same piece of copper. Returns { pixels: RGBA, lines: [[pixel, level]] }.
 */
export function paint(f, triangles, view, width, height, values, levels, palette, lines) {
  const pixels = new Uint8ClampedArray(width * height * 4);
  const bands = new Uint8Array(width * height).fill(NONE);
  let last = 0, a = 0, b = 0, c = 0;
  for (let row = 0, at = 0; row < height; row++) {
    const y = view.y + (row + 0.5) / view.k;
    for (let col = 0; col < width; col++, at++) {
      const n = triangles[at];
      if (!n) continue;
      if (n !== last) { [a, b, c] = plane(f, n - 1, values); last = n; }
      const v = a * (view.x + (col + 0.5) / view.k) + b * y + c;
      if (Number.isNaN(v)) continue;
      let band = 0;
      while (band < levels.length && v >= levels[band]) band++;
      bands[at] = band;
    }
  }
  const { corners } = f;
  const joined = (m, n) => {
    if (m === n) return true;
    for (let i = 3 * m - 3; i < 3 * m; i++) for (let j = 3 * n - 3; j < 3 * n; j++) if (corners[i] === corners[j]) return true;
    // Seen from far away there are whole triangles between two pixels.
    return view.k < 15;
  };
  const found = [];
  for (let row = 0, at = 0; row < height; row++) {
    for (let col = 0; col < width; col++, at++) {
      const band = bands[at];
      if (band === NONE) continue;
      let colour = palette[band];
      for (const next of [col + 1 < width ? at + 1 : at, row + 1 < height ? at + width : at]) {
        if (bands[next] === band || bands[next] === NONE || !joined(triangles[at], triangles[next])) continue;
        colour = lines[band];
        if (Math.abs(bands[next] - band) === 1) found.push([at, Math.min(band, bands[next])]);
        break;
      }
      pixels[4 * at] = colour[0];
      pixels[4 * at + 1] = colour[1];
      pixels[4 * at + 2] = colour[2];
      pixels[4 * at + 3] = 255;
    }
  }
  return { pixels, lines: found };
}

/**
 * Where to write the levels beside their lines: [{ x, y, level }] in pixels, some distance apart, more
 * for the same level, and away from what is written at `taken`. `inside(x, y)` says whether a pixel is
 * on copper.
 */
export function placeLabels(lines, width, height, scale, taken, inside) {
  const out = [];
  const margin = 28 * scale;
  for (const [at, level] of lines) {
    const x = at % width, y = Math.floor(at / width);
    if (x < margin || y < margin || x > width - margin || y > height - margin) continue;
    if (out.some((o) => Math.hypot((o.x - x) / 1.6, o.y - y) < (o.level === level ? 170 : 40) * scale)) continue;
    if (taken.some((o) => Math.abs(o.x - x) < 62 * scale && Math.abs(o.y - y) < 16 * scale)) continue;
    if (inside(x, y)) out.push({ x, y, level });
    if (out.length > 60) break;
  }
  return out;
}

/** The smallest and the largest value there is: [least, most]. */
export function extent(fields, name) {
  let least = Infinity, most = -Infinity;
  for (const f of fields) for (const v of f[name]) { if (v < least) least = v; if (v > most) most = v; }
  return least <= most ? [least, most] : [0, 0];
}

/**
 * The value that only `share` of the copper is above. The very highest is in a few hair-thin
 * triangles where current turns into a hole or around a corner, and says little about the rest.
 */
export function commonMost(fields, name, share = 0.002) {
  const TENTH = 20;
  const areas = new Map();
  let all = 0;
  for (const f of fields) {
    for (let i = 0; i < f[name].length; i++) {
      if (!(f[name][i] > 0)) continue;
      const step = Math.floor(Math.log10(f[name][i]) * TENTH);
      areas.set(step, (areas.get(step) || 0) + f.weight[i]);
      all += f.weight[i];
    }
  }
  let above = 0;
  for (const step of [...areas.keys()].sort((a, b) => b - a)) {
    above += areas.get(step);
    if (above > all * share) return 10 ** ((step + 1) / TENTH);
  }
  return 0;
}
