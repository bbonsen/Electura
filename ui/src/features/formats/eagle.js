// Autodesk Eagle: the XML files of version 6 and later. The work is done by crates/electura-eagle.

import { call } from '../../core.js';

const safe = (name) => name.replace(/[/\\:*?"<>|]/g, '_') || 'project';

export default {
  name: 'Eagle',
  design: { ext: ['sch', 'brd'], pick: 'Eagle schematic and its board (choose both)', command: 'import.eagleProject' },
  board: { ext: ['brd'], command: 'import.eagleBoard' },
  library: { ext: ['lbr'], command: 'import.eagleLibrary' },
  exports: [
    { label: 'Eagle schematic and board (.sch, .brd)', run: (project) => call('export.eagleProject', { project }) },
    {
      label: 'Eagle library of this project (.lbr)',
      run: (project) => {
        const symbols = Object.values(project.symbols);
        if (!symbols.length) throw new Error('This project has no components yet.');
        const { text, warnings } = call('export.eagleLibrary', { symbols, footprints: Object.values(project.footprints || {}) });
        return { files: [{ name: `${safe(project.name)}.lbr`, text }], warnings };
      },
    },
  ],
};
