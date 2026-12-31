// Footprints that are there already and may fit a package of a datasheet: by family, number of pins and,
// as far as both are known, size.

/** Ways a family is called in the names of footprints. */
const SAME = { SOIC: ['SOIC', 'SO', 'SOP'], TSSOP: ['TSSOP', 'HTSSOP'], SSOP: ['SSOP', 'QSOP'], MSOP: ['MSOP', 'VSSOP'], DFN: ['DFN', 'WSON', 'VSON', 'SON', 'WDFN', 'UDFN'], QFP: ['LQFP', 'TQFP', 'QFP', 'HTQFP'], QFN: ['QFN', 'VQFN', 'WQFN', 'UFQFPN', 'TQFN', 'HVQFN'], DIP: ['DIP'], BGA: ['BGA', 'UFBGA', 'WLCSP'], LGA: ['LGA'] };

const parse = (id) => {
  const name = id.split(':').pop();
  const n = (re) => { const m = re.exec(name); return m ? m.slice(1).map(Number) : null; };
  return { name, body: n(/_(\d+(?:\.\d+)?)x(\d+(?:\.\d+)?)mm/), pitch: n(/_P(\d+(?:\.\d+)?)mm/)?.[0], pad: n(/_EP(\d+(?:\.\d+)?)x(\d+(?:\.\d+)?)mm/), row: n(/_W(\d+(?:\.\d+)?)mm/)?.[0] };
};

/**
 * Footprints for `pack` = { family, kind, pins, name, fields }, best first: [{ id, sure, note }]. `sure` is
 * true when body and pitch are the same, not only the name and the number of pins.
 */
export function standards(catalog, pack) {
  if (!pack) return [];
  const f = (k) => pack.fields?.[k]?.value || 0;
  const out = [];
  for (const { id } of catalog) {
    const p = parse(id);
    let fit = false;
    if (/^(SOT|TO|SC|SOD|DO)-/.test(pack.family)) {
      fit = [pack.name, pack.family].some((n) => new RegExp(`(^|_)${n.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?![0-9])`).test(p.name));
      const pins = +(/(?:SOT|TSOT|TO|SC)-\d+-(\d+)/.exec(p.name)?.[1] || 0);
      if (fit && pins && pack.pins && pins !== pack.pins && pins !== pack.pins - 1) fit = false;
      if (fit) out.push({ id, sure: false, note: 'Same name; compare the size with the datasheet.', rank: (/TabPin2/.test(p.name) ? 0 : 1) + p.name.length / 100 });
      continue;
    }
    fit = pack.pins > 0 && (SAME[pack.family] || []).some((n) => new RegExp(`^${n}-${pack.pins}(?![0-9])`).test(p.name));
    if (!fit) continue;
    const off = [p.body && f('bodyW') ? Math.min(Math.hypot(p.body[0] - f('bodyW'), p.body[1] - f('bodyL')), Math.hypot(p.body[1] - f('bodyW'), p.body[0] - f('bodyL'))) : null, p.pitch && f('pitch') ? Math.abs(p.pitch - f('pitch')) * 10 : null, p.pad && f('epW') ? Math.hypot(p.pad[0] - f('epW'), p.pad[1] - f('epL')) / 2 : null];
    const known = off.filter((x) => x != null);
    if (known.some((x) => x > 0.6)) continue;
    const pads = !!p.pad === !!f('epW');
    const sure = known.length >= 2 && known.every((x) => x < 0.25) && pads;
    out.push({ id, sure, note: sure ? 'Body and pitch are those of the datasheet.' : pack.kind === 'dip' ? 'Same number of pins; compare the distance of the rows.' : 'Same name and number of pins; compare the size with the datasheet.', rank: known.reduce((s, x) => s + x, 0) + (pads ? 0 : 1) + (/Socket|LongPads/.test(p.name) ? 3 : 0) });
  }
  return out.sort((a, b) => a.rank - b.rank).map(({ rank, ...x }) => x);
}
