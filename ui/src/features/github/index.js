// Versions of a project: comparing them, merging copies that were changed at the same time, and the
// repository the project is kept in.

import { register, style } from '../../shell.js';
import { state, wholeProject } from '../../store.js';
import { openTextFile } from '../../platform.js';
import { showComparison, showMerge, readProject } from './compare.js';
import './repository.js';

style(new URL('./github.css', import.meta.url));

async function pickProject(what) {
  const f = await openTextFile(what, ['electura', 'json']);
  return f && { name: f.name, project: readProject(f.text, f.name) };
}

async function compareWithFile() {
  const other = await pickProject('Electura project to compare with');
  if (!other) return;
  showComparison({ before: other.project, after: wholeProject(), title: `From ${other.name} to ${state.project.name}`, from: other.name, to: 'This project' });
}

async function mergeFile() {
  const other = await pickProject('The other copy of this project');
  if (!other) return;
  showMerge({ theirs: other.project, from: other.name, title: `Merge ${other.name}`, askBase: async () => (await pickProject('The version both copies come from'))?.project });
}

register({
  id: 'github',
  menu: [
    { menu: 'file', group: 'project', order: 1, label: 'Compare with a file…', action: compareWithFile },
    { menu: 'file', group: 'project', order: 1, label: 'Merge another copy…', action: mergeFile },
  ],
});
