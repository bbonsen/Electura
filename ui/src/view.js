// Which layout is on screen. A project keeps its first layout in `board` and the others in `layouts`.
// While the window shows another one, that one stands in `board` and the first one in its place, so
// that every tool, panel and feature finds the board it works on in `project.board`. The layouts the
// configurations name change along, which keeps the project whole and correct at any time: commands
// of the core understand it either way. The file always has them in their own order.

/** Exchange the first layout and the one with this id. Doing it twice changes nothing. */
function exchange(project, id) {
  const other = project.layouts.find((l) => l.id === id);
  const first = project.board;
  project.board = other.board;
  // A project may have further layouts before it has a first one; `noFirst` keeps that in mind.
  other.board = first || {};
  if (project.noFirst) delete project.board;
  if (first || project.noFirst) delete project.noFirst; else project.noFirst = true;
  for (const c of project.configurations || []) {
    if (!c.layout) c.layout = id;
    // Left in as null while another layout is in view, so that it is saved where it was in the file.
    else if (c.layout === id) { if (project.inView) delete c.layout; else c.layout = null; }
  }
}

/** The layout in `project.board`: its id, or '' for the first one. */
export const layoutSeen = (project) => project?.inView || '';
/** Whether a project that has its layouts in their own places has this one. */
export const hasLayout = (project, id) => id === '' || !!project.layouts?.some((l) => l.id === id);

/** Give the project that a command of the core returned the marks of the one it was given. */
export function markAs(next, project) {
  for (const key of ['inView', 'noFirst']) if (project[key]) next[key] = project[key];
  return next;
}

/** Put the layout with this id, '' for the first, into `project.board`. Changes the project. */
export function seenAs(project, id = '') {
  if (layoutSeen(project) === id) return project;
  if (project.inView) exchange(project, project.inView);
  delete project.inView;
  if (id) {
    exchange(project, id);
    project.inView = id;
  }
  return project;
}
