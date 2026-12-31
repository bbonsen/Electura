// Small PDFs for tests: text at a place and straight lines, nothing else. Datasheets of makers are
// protected by copyright, so none is kept here; these are made up.
//
//   makePdf([{ text: [[x, y, 'text', size, turn]], lines: [[x1, y1, x2, y2]], fills: [[x, y, w, h]] }])
//
// Places are in points from the top left of a page of 595 x 842; y of a text is its base line.
// `turn` 90 lets it read upwards.

const PAGE = [595, 842];
const esc = (t) => t.replace(/[\\()]/g, '\\$&');

export function makePdf(pages) {
  const objects = ['<< /Type /Catalog /Pages 2 0 R >>', '', '<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>'];
  const kids = [];
  for (const { text = [], lines = [], fills = [] } of pages) {
    const flip = (y) => PAGE[1] - y;
    const body = [
      ...fills.map(([x, y, w, h]) => `0.8 g ${x} ${flip(y + h)} ${w} ${h} re f 0 g`),
      '0.5 w', ...lines.map(([x1, y1, x2, y2]) => `${x1} ${flip(y1)} m ${x2} ${flip(y2)} l S`),
      ...text.map(([x, y, t, size = 9, turn = 0]) => `BT /F1 ${size} Tf ${turn ? '0 1 -1 0' : '1 0 0 1'} ${x} ${flip(y)} Tm (${esc(t)}) Tj ET`),
    ].join('\n');
    objects.push(`<< /Length ${body.length} >>\nstream\n${body}\nendstream`);
    objects.push(`<< /Type /Page /Parent 2 0 R /MediaBox [0 0 ${PAGE.join(' ')}] /Contents ${objects.length} 0 R /Resources << /Font << /F1 3 0 R >> >> >>`);
    kids.push(`${objects.length} 0 R`);
  }
  objects[1] = `<< /Type /Pages /Kids [${kids.join(' ')}] /Count ${kids.length} >>`;
  let out = '%PDF-1.4\n';
  const at = objects.map((o, i) => { const pos = out.length; out += `${i + 1} 0 obj\n${o}\nendobj\n`; return pos; });
  const start = out.length;
  out += `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n${at.map((p) => `${String(p).padStart(10, '0')} 00000 n \n`).join('')}trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${start}\n%%EOF\n`;
  return Uint8Array.from(out, (c) => c.charCodeAt(0));
}

/** A table with lines around its cells: `cols` are the edges, `rows` lists of texts. */
export function table(x, y, cols, rows, { height = 16, ruled = true } = {}) {
  const text = [], lines = [];
  const edges = cols.map((c) => x + c);
  rows.forEach((r, i) => r.forEach((t, c) => { if (t) text.push([edges[c] + 4, y + i * height + 11, t]); }));
  const bottom = y + rows.length * height;
  if (ruled) {
    for (let i = 0; i <= rows.length; i++) lines.push([edges[0], y + i * height, edges.at(-1), y + i * height]);
    for (const e of edges) lines.push([e, y, e, bottom]);
  }
  return { text, lines, bottom };
}

/** Pins around a package: numbers inside, names outside. `names` runs on from pin 1; `sides` is 2 or 4. */
export function drawing(x, y, names, sides = 2, step = 14) {
  const text = [];
  const n = names.length / sides, size = 7, span = (n + 1) * step;
  const width = (t, s = size) => t.length * s * 0.6;
  names.forEach((name, i) => {
    const side = Math.floor(i / n), k = i % n, num = String(i + 1);
    const down = y + (k + 1) * step, up = y + (n - k) * step, across = x + (k + 1) * step, back = x + (n - k) * step;
    if (side === 0) text.push([x + 3, down, num, size], [x - 14 - width(name), down, name, size]);
    else if (sides === 2 || side === 2) text.push([x + span - 3 - width(num), up, num, size], [x + span + 14, up, name, size]);
    else if (side === 1) text.push([across, y + span - 4, num, size], [across + 5, y + span + 14 + width(name), name, size, 90]);
    else text.push([back, y + 9, num, size], [back + 5, y - 14, name, size, 90]);
  });
  const b = [x, y, x + span, y + span];
  return { text, lines: [[b[0], b[1], b[2], b[1]], [b[2], b[1], b[2], b[3]], [b[0], b[3], b[2], b[3]], [b[0], b[1], b[0], b[3]]] };
}

export const page = (...parts) => ({ text: parts.flatMap((p) => p.text || []), lines: parts.flatMap((p) => p.lines || []), fills: parts.flatMap((p) => p.fills || []) });
