// Opens a PDF and gives what is on its pages: words with their place, the lines of tables and drawings,
// and a picture of the page. Reading the file is Mozilla's pdf.js (pdfjs/, see README.md there), which
// is loaded with the first datasheet and runs in a worker of its own.
//
// Places are in points from the top left corner of the page, y down, as the page is looked at.

import { wordsOf, linesOf } from './words.js';

const LIBRARY = new URL('./pdfjs/pdf.min.mjs', import.meta.url).href;
const WORKER = new URL('./pdfjs/pdf.worker.min.mjs', import.meta.url).href;

/** More than any datasheet; what is larger was most likely chosen by mistake. */
export const LIMIT = 80e6;

let library = null;
async function load() {
  library ||= import(LIBRARY).then((lib) => { lib.GlobalWorkerOptions.workerSrc = WORKER; return lib; }, (err) => { library = null; throw err; });
  return library;
}

/** Product of two PDF matrices: first `m`, then `n`. */
const mul = (n, m) => [
  n[0] * m[0] + n[2] * m[1], n[1] * m[0] + n[3] * m[1],
  n[0] * m[2] + n[2] * m[3], n[1] * m[2] + n[3] * m[3],
  n[0] * m[4] + n[2] * m[5] + n[4], n[1] * m[4] + n[3] * m[5] + n[5],
];
const put = (m, x, y) => [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]];

/** The straight lines, upright or level, among what a page draws: { x1, y1, x2, y2 } from left to right or top to bottom. */
export function rulesOf({ fnArray, argsArray }, OPS, view) {
  const out = [];
  const stack = [];
  let m = view;
  const line = (a, b) => {
    const [x1, y1] = put(m, ...a), [x2, y2] = put(m, ...b);
    const dx = Math.abs(x1 - x2), dy = Math.abs(y1 - y2);
    if (Math.min(dx, dy) > 0.6 || Math.max(dx, dy) < 4) return;
    out.push({ x1: Math.min(x1, x2), y1: Math.min(y1, y2), x2: Math.max(x1, x2), y2: Math.max(y1, y2) });
  };
  for (let i = 0; i < fnArray.length; i++) {
    const args = argsArray[i];
    switch (fnArray[i]) {
      case OPS.save: stack.push(m); break;
      case OPS.restore: m = stack.pop() || view; break;
      case OPS.transform: m = mul(m, args); break;
      case OPS.paintFormXObjectBegin: stack.push(m); if (args[0]) m = mul(m, args[0]); break;
      case OPS.paintFormXObjectEnd: m = stack.pop() || view; break;
      case OPS.constructPath: {
        const [paint, [path]] = args;
        if (!path?.length || paint === OPS.endPath || paint === OPS.clip || paint === OPS.eoClip) break;
        const filled = [OPS.fill, OPS.eoFill].includes(paint);
        const parts = [];
        for (let k = 0; k < path.length;) {
          const op = path[k++];
          if (op === 0) parts.push([[path[k++], path[k++]]]);
          else if (op === 1) parts.at(-1)?.push([path[k++], path[k++]]);
          else if (op === 2) { k += 4; parts.at(-1)?.push(null, [path[k++], path[k++]]); }
          else if (op === 3) { k += 2; parts.at(-1)?.push(null, [path[k++], path[k++]]); }
          else if (op === 4) parts.at(-1)?.push(parts.at(-1)[0]);
          else break;
        }
        for (const p of parts) {
          if (filled) {
            // A thin bar is a line; an area with a colour ends where a cell does.
            const c = p.filter(Boolean).map((q) => put(m, ...q));
            if (p.includes(null) || c.length < 4) continue;
            const x = c.map((q) => q[0]), y = c.map((q) => q[1]);
            const box = [Math.min(...x), Math.min(...y), Math.max(...x), Math.max(...y)];
            const [w, ht] = [box[2] - box[0], box[3] - box[1]];
            if (!c.every((q) => (Math.abs(q[0] - box[0]) < 0.6 || Math.abs(q[0] - box[2]) < 0.6) && (Math.abs(q[1] - box[1]) < 0.6 || Math.abs(q[1] - box[3]) < 0.6))) continue;
            if (ht < 1.6 && w > 4) out.push({ x1: box[0], y1: (box[1] + box[3]) / 2, x2: box[2], y2: (box[1] + box[3]) / 2 });
            else if (w < 1.6 && ht > 4) out.push({ x1: (box[0] + box[2]) / 2, y1: box[1], x2: (box[0] + box[2]) / 2, y2: box[3] });
            else if (w > 12 && ht > 7) {
              const area = { area: true };
              out.push({ ...area, x1: box[0], y1: box[1], x2: box[2], y2: box[1] }, { ...area, x1: box[0], y1: box[3], x2: box[2], y2: box[3] },
                { ...area, x1: box[0], y1: box[1], x2: box[0], y2: box[3] }, { ...area, x1: box[2], y1: box[1], x2: box[2], y2: box[3] });
            }
          } else for (let k = 1; k < p.length; k++) if (p[k] && p[k - 1]) line(p[k - 1], p[k]);
        }
        break;
      }
      default:
    }
  }
  return out;
}

/** What went wrong with a file, in words that help. */
function explain(err) {
  const name = err?.name || '';
  if (name === 'PasswordException') return new Error('This PDF opens with a password only. Save a copy without one and open that.');
  if (name === 'InvalidPDFException' || name === 'FormatError') return new Error('This file cannot be read as a PDF. It may be damaged, or be a web page saved under the name of one.');
  return err instanceof Error ? err : new Error(String(err?.message || err));
}

/** Open a PDF from its bytes. */
export async function openPdf(bytes) {
  if (bytes.length > LIMIT) throw new Error(`This file is larger than ${LIMIT / 1e6} MB. Open the datasheet of the part alone.`);
  const lib = await load();
  let doc;
  try {
    // Scripts in the file are never run, forms are drawn as they are, and nothing is fetched from anywhere.
    doc = await lib.getDocument({ data: bytes, verbosity: 0, enableXfa: false, stopAtErrors: false, disableAutoFetch: true, disableStream: true, useWorkerFetch: false }).promise;
  } catch (err) {
    throw explain(err);
  }
  return new Sheet(doc, lib);
}

class Sheet {
  constructor(doc, lib) {
    this.doc = doc;
    this.lib = lib;
    this.count = doc.numPages;
    this.known = new Map();
  }

  /** Page `n`, counted from 1, with its words: { n, width, height, words, lines, turned }. */
  async page(n) {
    if (this.known.has(n)) return this.known.get(n);
    const page = await this.doc.getPage(n);
    const view = page.getViewport({ scale: 1 });
    const content = await page.getTextContent();
    const words = wordsOf(content.items, view.transform, view);
    const out = { n, width: view.width, height: view.height, words, lines: linesOf(words), rules: null };
    this.known.set(n, out);
    page.cleanup();
    return out;
  }

  /** The page with its rules, which take longer to get. */
  async drawn(n) {
    const out = await this.page(n);
    if (!out.rules) {
      const page = await this.doc.getPage(n);
      out.rules = rulesOf(await page.getOperatorList(), this.lib.OPS, page.getViewport({ scale: 1 }).transform);
      page.cleanup();
    }
    return out;
  }

  /**
   * Draw page `n` on a canvas, `scale` pixels to a point. Returns { done, cancel }: a page that is no
   * longer looked at need not be finished.
   */
  render(n, canvas, scale) {
    let task = null, off = false;
    const done = (async () => {
      const page = await this.doc.getPage(n);
      if (off) return false;
      const viewport = page.getViewport({ scale });
      canvas.width = Math.max(1, Math.round(viewport.width));
      canvas.height = Math.max(1, Math.round(viewport.height));
      task = page.render({ canvas, viewport, background: '#ffffff', annotationMode: this.lib.AnnotationMode.DISABLE });
      try { await task.promise; } catch (err) { if (off || err?.name === 'RenderingCancelledException') return false; throw err; }
      return true;
    })();
    return { done, cancel: () => { off = true; task?.cancel(); } };
  }

  /** Page `n` as a picture for a model: base64 of a JPEG whose longer side is `size` pixels. */
  async picture(n, size = 1500) {
    const { width, height } = await this.page(n);
    const canvas = document.createElement('canvas');
    await this.render(n, canvas, size / Math.max(width, height)).done;
    const url = canvas.toDataURL('image/jpeg', 0.85);
    canvas.width = canvas.height = 0;
    return url.slice(url.indexOf(',') + 1);
  }

  close() { void this.doc.loadingTask.destroy(); this.known.clear(); }
}
