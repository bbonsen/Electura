# Features

Each folder here is one feature. The app loads `<name>/index.js` because the folder exists: no other
file has to know about it. [`_sample/`](_sample/index.js) uses everything described below; see it at
work with `node scripts/dev-server.mjs 5181` and `http://localhost:5181/?feature=_sample`.

The development server lists the folders on every reload. The desktop app and a hosted build read
`ui/core/features.json`, which `npm run wasm` writes.

## register()

```js
import { register, style } from '../../shell.js';
style(new URL('./name.css', import.meta.url));
register({ id: 'name', menu, tools, panels, dialogs, overlays, commands, shortcuts, keys });
```

Every part is a list and optional. All entries may have `mode` (`'schematic'` or `'board'`; both when
left out), `when()` (shown while it returns true; call `refresh()` when the answer changes) and
`order` (lower comes first, 0 by default). A wrong or taken id, or a taken key, throws.

| Part | Entry |
|---|---|
| `menu` | `{ menu: 'file' \| 'tools' \| 'help', group, label, action, key? }`. Groups of *File*: `project`, `import`, `export`. In *Tools* the name of the group is its heading. |
| `tools` | `{ id, mode, icon, tip, key?, group?, hint?, options?(bar), choose?(), active?(), pointer?(kind, at), press?(event) }`. `icon` is a name from `ui.js` or an SVG path on a 24 × 24 grid. `pointer` gets `'down'`, `'move'`, `'up'` and `{ x, y, gx, gy, event }`, `gx` and `gy` snapped to the grid. |
| `panels` | `{ id, side: 'left' \| 'right' \| 'bottom', title, draw(el), on: [events], className?, grow?, head?() }`, or `mount(el)` for a panel that redraws itself. The element has the panel's id. At the bottom, `status()` gives `{ kind: 'ok' \| 'warn' \| 'error', badge, text }`. |
| `dialogs` | `{ id, mount(dialog), open?(dialog, ...args), className? }`, opened with `openDialog(id, ...args)`. |
| `overlays` | `{ id, mode, title?, color?, draw(ctx, view) }`. On the board it is drawn over the copper and under the names and the connections still to make, in millimetres; `view` is `{ x, y, k, px, width, height, layer, layerVisible(i), colors }`, with `px` one screen pixel. On a sheet it is drawn on top, in the sheet's units, and `view` is `{ x, y, k, px, width, height, colors }`. With a `title` it can be hidden in the list of layers, where `color` (CSS) marks it. Its marks can be picked with the select tool: `pointer?(kind, at)` and `press?(event)` as for tools, where `true` for `'down'` takes the pointer until `'up'`. |
| `commands` | `{ id, title, run, key? }`, found with `Ctrl+Shift+P`. Menu entries and tools are found there without a command of their own. |
| `shortcuts` | `{ key: 'Ctrl+Shift+K', title, run }`. `Ctrl` is `⌘` on a Mac. Keys the drawing uses itself win. |
| `keys` | `{ key, title, group? }`: a key your feature reads itself, for the list of keys in the help. `'R / Shift+R'` names two; `group` is a heading such as *While routing*. |

## Help

Every menu entry, tool, panel, dialog, command and check finding needs a place in the pages of `docs/help/`, which
the app, GitHub and the [online help](https://bbonsen.github.io/Electura/) show; `ui/tests/help.test.mjs` fails
until it has one. Under the heading of the section that explains it, name it in a comment, one topic per line:

```
## Count things

<!-- help
menu/tools/Sample/Count to 50 million
tool/board/sample-mark
dialog/sample
finding/drc/short
-->
```

`helpButton('dialog/sample')` from `shell.js` makes the question mark that leads there: put one in the head of a dialog
or panel and beside each finding. Tools have theirs in the hint.

Events for `on` are listed in `store.js`.

Several projects can be open, each in a tab, and `state` is that of the one in front. `project` says that another
one is in view: drop what you know of the old one. Open a project with `openProject(project, { file, dirty })`; it
gets a tab of its own, so nothing has to be asked. After an `await` the user may be in another project: take
`currentTab()` before it, and write to that.

On a Mac the entries of `menu` are in the menu bar too. A key shows there when it starts with `Ctrl` or is a
function key.

Ask with `await confirm('…?')` from `platform.js`, never with `window.confirm`: in the desktop app that
one counts as yes before the user has answered.

Put off drawing with `nextFrame(fn)` from `frame.js`, not with `requestAnimationFrame`: a window that is
covered gets no frames, and would show the old drawing until it is uncovered.

## Which board, and what is fitted

`state.project.board` is the layout in view, whichever that is. Pass `config: state.config` to a command
that has to know what is fitted. For something about the whole project, such as an export of all
layouts, take `wholeProject()` and put a changed copy back with `replaceWhole(copy)`. The event `config`
says that another configuration came into view, with `{ layout: true }` when the board is another one.

## Long work and changes to the design

```js
const { result, stopped } = await runJob('place.run', { project }, { title: 'Placing components', keep: true });
if (result) await showProposal(result, { base: project });   // 'accepted' or 'rejected'
```

`runJob` (`jobs.js`) runs a job of the core in a web worker, with a progress bar and a Stop button.
`showProposal` (`proposal/index.js`) shows what would change and applies what the user accepts as one
undo step. Take a copy of the project, or the project as it was, as `base`: what the user changes
meanwhile is then kept.
