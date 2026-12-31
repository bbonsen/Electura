// The tool that places the flag "Supplied". It marks a net as supplied from outside the drawing, so
// that the electrical check stops asking where the supply comes from.

import { register } from '../../shell.js';
import { setTool } from '../../store.js';
import { findSymbol } from '../../library.js';
import { toast } from '../../ui.js';

const FLAG = 'builtin:Supplied';

function place() {
  const symbol = findSymbol(FLAG);
  if (!symbol) return toast('The library with the flag is not loaded.', 'error');
  setTool('place', { symbol });
}

register({
  id: 'supplied',
  // While the flag is being placed the tool in use is "Add part", as for every symbol.
  tools: [{ id: 'supplied', mode: 'schematic', group: 'add', icon: 'M7 21V4 M7 4l11 4-11 4', tip: 'Flag "Supplied": this net gets its supply from outside', choose: place, active: () => false }],
});
