# Plugins

<!-- help
menu/tools/Plugins/Plugins…
dialog/plugins
-->

A plugin adds commands, panels or checks to Electura. Somebody else made it. Before it is installed you see what it
wants to do, and it gets nothing more than that.

Open **Tools ▸ Plugins…** to install, switch off or remove one.

## Install one

* **Install from a file…** takes a plugin you have as a `.wasm` file.
* **From a repository** takes the address of a repository, such as `https://github.com/owner/name`. Electura first
  asks the repository what it has, and downloads the plugin only after you say yes. Put `#` and the name of a
  branch or tag behind the address for a version other than the newest. This needs the desktop app, and `git` on
  your computer. In a browser, download the `.wasm` file from there yourself and choose it here.
* **Examples** come with Electura: a check, a parts list in another format, and a panel that places components on
  a circle.

Electura then shows where the plugin is from, its version, its size and what it may do:

| It may | That means |
|---|---|
| read the design | It gets the project that is open, and no other. |
| propose changes | It can make a changed design. You see every change and accept or reject it. |
| open and save files | Only text files, and each time you pick the file yourself. |
| exchange data with a host | Only with the hosts named there, and in the desktop app only. |

A plugin that reads the design *and* uses the internet could send your design away. Nobody looks at plugins for
you: install one only if you trust where it comes from.

No plugin can reach your keys for suppliers and the assistant, other projects, or other files.

## Use one

Commands of a plugin are in the menus **Tools** and **File**, or are found with `Ctrl+Shift+P`. Its panels are tabs
on the right. When a plugin wants to change the design, its changes open as a
[proposal](assistant.md). One undo takes an accepted proposal back.

## What the checks of plugins find

<!-- help
panel/plugin-findings
-->

The checks of plugins run while you work, and their findings are in the list **Plugin checks** at the bottom. Click
one to go to its part or net. What a finding means is up to the plugin; its name is at the end of the line.

## When a plugin does not work

Electura ends a plugin that crashes, takes too long or uses too much memory. Your design stays as it was. It says
which plugin it was and why, and does not start it again by itself: press **Try again** for that.

When it keeps happening, switch the plugin off or remove it, and tell its maker.

## Update, switch off, remove

Nothing is installed or updated by itself. For a plugin from a repository, press **Look for an update…**. For one
from a file, install the new file. Electura asks again, and puts what is new among the permissions first.

Clear the mark before a plugin to switch it off: its commands, panels and checks are gone until you set it again.
**Remove…** deletes it. Your designs stay as they are.

Want to make one yourself? See [Make a plugin or a script](making-plugins.md).
