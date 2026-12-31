// The commands of the desktop app for the repository of a project (`electura-app/src/git.rs`). A
// browser page has none: git needs the files on this computer.

import { isDesktop } from '../../platform.js';

export const available = isDesktop;

/** Call one of them. A failure is an Error with `kind`: what the interface can offer to do about it. */
export async function repo(command, args = {}) {
  try {
    return await window.__TAURI__.core.invoke('repo_' + command, args);
  } catch (err) {
    throw Object.assign(new Error(err?.message || String(err)), { kind: err?.kind || 'other' });
  }
}
