// The line of a track that has arcs. A track keeps its points, and beside them which of its stretches
// are arcs: { at: index of the stretch, angle: degrees, clockwise on screen }. The core works with the
// same points: crates/electura-core/src/shape.rs.

/** How far the points of a curve may be from it, in mm. */
const ERROR = 0.002;
const RAD = Math.PI / 180;
const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
const len = (v) => Math.hypot(v[0], v[1]);
const along = (p, d, t) => [p[0] + d[0] * t, p[1] + d[1] * t];
const unit = (v) => { const l = len(v) || 1; return [v[0] / l, v[1] / l]; };
const turnOf = (u, v) => Math.atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]);
const tidy = (v) => Math.round(v * 1e6) / 1e6;

const angleAt = (t, i) => (t.arcs?.length ? t.arcs.find((a) => a.at === i)?.angle || 0 : 0);

/** The arc from a to b: { a, b, c: its centre, r, from: the angle where it begins, sweep }, in radians. */
function arcOf(a, b, angle) {
  const sweep = angle * RAD, d = sub(b, a), l = len(d);
  if (!sweep || l < 1e-9) return null;
  const off = 0.5 / Math.tan(sweep / 2);
  const c = [(a[0] + b[0]) / 2 - d[1] * off, (a[1] + b[1]) / 2 + d[0] * off];
  return { a, b, c, r: l / 2 / Math.abs(Math.sin(sweep / 2)), from: Math.atan2(a[1] - c[1], a[0] - c[0]), sweep };
}

/** The stretches of a track: [{ a, b, arc }], where `arc` is null for a straight one. */
const stretches = (t) => t.pts.slice(1).map((b, i) => ({ a: t.pts[i], b, arc: arcOf(t.pts[i], b, angleAt(t, i)) }));

/** The track as points that follow its arcs. Without arcs these are its own. */
export function trackPoints(t) {
  const pts = t.pts || [];
  if (!t.arcs?.length || pts.length < 2) return pts;
  const out = [];
  for (const { a, arc } of stretches(t)) {
    out.push(a);
    if (!arc) continue;
    const step = 2 * Math.acos(1 - Math.min(ERROR / arc.r, 0.3));
    const n = 2 * Math.ceil(Math.max(1, Math.abs(arc.sweep) / step / 2));
    for (let i = 1; i < n; i++) { const at = arc.from + (arc.sweep * i) / n; out.push([arc.c[0] + arc.r * Math.cos(at), arc.c[1] + arc.r * Math.sin(at)]); }
  }
  out.push(pts.at(-1));
  return out;
}

/** Make the track the path of a canvas. */
export function traceTrack(ctx, t) {
  ctx.beginPath();
  const pts = t.pts || [];
  if (!pts.length) return;
  ctx.moveTo(pts[0][0], pts[0][1]);
  for (let i = 1; i < pts.length; i++) {
    const arc = t.arcs?.length ? arcOf(pts[i - 1], pts[i], angleAt(t, i - 1)) : null;
    if (arc) ctx.arc(arc.c[0], arc.c[1], arc.r, arc.from, arc.from + arc.sweep, arc.sweep < 0);
    else ctx.lineTo(pts[i][0], pts[i][1]);
  }
}

export const lengthOf = (t) => stretches(t).reduce((s, { a, b, arc }) => s + (arc ? arc.r * Math.abs(arc.sweep) : len(sub(b, a))), 0);

/** The place on stretch `i` that is nearest to a point. */
export function nearestOn(t, i, x, y) {
  const a = t.pts[i], b = t.pts[i + 1];
  const arc = arcOf(a, b, angleAt(t, i));
  if (!arc) {
    const d = sub(b, a), l = d[0] * d[0] + d[1] * d[1];
    return along(a, d, l ? Math.min(1, Math.max(0, ((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l)) : 0);
  }
  const at = Math.atan2(y - arc.c[1], x - arc.c[0]);
  const gone = ((Math.sign(arc.sweep) * (at - arc.from)) % (2 * Math.PI) + 2 * Math.PI) % (2 * Math.PI);
  if (gone <= Math.abs(arc.sweep)) return [arc.c[0] + arc.r * Math.cos(at), arc.c[1] + arc.r * Math.sin(at)];
  return len(sub(a, [x, y])) < len(sub(b, [x, y])) ? a : b;
}

export const isArc = (t, i) => angleAt(t, i) !== 0;

// ---- corners ------------------------------------------------------------------------------------------

/** Which way an arc goes where it begins (0) or ends (1). */
const heading = (arc, end) => { const at = arc.from + arc.sweep * end, s = Math.sign(arc.sweep); return [-Math.sin(at) * s, Math.cos(at) * s]; };
const headingOf = (s, end) => (s.arc ? heading(s.arc, end) : unit(sub(s.b, s.a)));

/** Which stretches are round corners: arcs that go on straight from what is before and after them. */
function roundOnes(list) {
  const smooth = (a, b) => Math.abs(turnOf(headingOf(a, 1), headingOf(b, 0))) < 0.01;
  const is = list.map((s, i) => !!(s.arc && list[i - 1] && list[i + 1] && Math.abs(s.arc.sweep) < 170 * RAD && smooth(list[i - 1], s) && smooth(s, list[i + 1])));
  // An arc beside one that is no corner has no side there.
  for (let again = true; again;) {
    again = false;
    is.forEach((yes, i) => { if (yes && [i - 1, i + 1].some((k) => list[k].arc && !is[k])) { is[i] = false; again = true; } });
  }
  return is;
}

/**
 * A track with its round corners made sharp: { pts, radius: by corner, arcs: those that are no corners,
 * from: for each point of the track the one here }. Moving a point of it and putting it back with
 * `setCorners` keeps the corners round.
 */
export function corners(t) {
  const out = { pts: [], radius: [], arcs: [], from: [] };
  const list = stretches(t);
  const is = roundOnes(list);
  const add = (p, r = 0) => { out.pts.push([...p]); out.radius.push(r); };
  for (let i = 0; i < t.pts.length; i++) {
    const now = list[i];
    out.from[i] = out.pts.length;
    if (is[i]) {
      out.from[i + 1] = out.pts.length;
      const u = list[i - 1].arc ? heading(now.arc, 0) : headingOf(list[i - 1], 1);
      add(along(now.a, u, now.arc.r * Math.tan(Math.abs(now.arc.sweep) / 2)), now.arc.r);
      // Its end belongs to it, unless the next corner begins there.
      if (!is[i + 1]) i++;
      continue;
    }
    if (now?.arc) out.arcs.push({ at: out.pts.length, angle: angleAt(t, i) });
    add(t.pts[i]);
  }
  return out;
}

/** Give a track these corners, each with its radius or as much of it as its sides have room for. */
export function setCorners(t, { pts, radius, arcs }) {
  const side = (i) => len(sub(pts[i + 1], pts[i]));
  const turns = pts.map((p, i) => (i > 0 && i < pts.length - 1 ? turnOf(unit(sub(p, pts[i - 1])), unit(sub(pts[i + 1], p))) : 0));
  const wide = (i) => Math.tan(Math.abs(turns[i] || 0) / 2);
  const ask = pts.map((_, i) => (radius[i] > 0 && Math.abs(turns[i]) > 1e-4 && Math.abs(turns[i]) < 175 * RAD ? radius[i] * wide(i) : 0));
  const got = ask.map((a, i) => (a ? Math.min(a, ...[[i - 1, i - 1], [i, i + 1]].map(([s, other]) => Math.max(side(s) / 2, side(s) - ask[other]))) : 0));
  const out = [], bent = [];
  pts.forEach((p, i) => {
    const own = arcs.find((a) => a.at === i);
    if (got[i] < 1e-4) { if (own) bent.push({ at: out.length, angle: own.angle }); out.push(p.map(tidy)); return; }
    const a = along(p, unit(sub(pts[i - 1], p)), got[i]), b = along(p, unit(sub(pts[i + 1], p)), got[i]);
    // Where two corners take a whole side between them, they meet in one point.
    if (!out.length || len(sub(out.at(-1), a)) > 1e-6) out.push(a.map(tidy));
    bent.push({ at: out.length - 1, angle: tidy(turns[i] / RAD) });
    out.push(b.map(tidy));
  });
  t.pts = out;
  if (bent.length) t.arcs = bent; else delete t.arcs;
}

/** How many corners a track has, round or not, and their radius if it is the same for all, else null. */
export function cornersOf(t) {
  const c = corners(t);
  const inner = c.pts.slice(1, -1).map((p, i) => i + 1).filter((i) => c.radius[i] || Math.abs(turnOf(unit(sub(c.pts[i], c.pts[i - 1])), unit(sub(c.pts[i + 1], c.pts[i])))) > 1e-3);
  const first = c.radius[inner[0]] || 0;
  return { count: inner.length, radius: inner.every((i) => Math.abs(c.radius[i] - first) < 1e-3) ? first : null };
}
