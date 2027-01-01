# Compare, merge, versions and GitHub

## Compare with a file

<!-- help
menu/file/project/Compare with a file…
dialog/compare-versions
-->

**File ▸ Compare with a file…** shows what is different between another `.electura` file and the project in view: as
a list in words, and in the drawing. Green was added, red was removed, and orange is different. Click a change to
see its place.

At the top you choose the sheet or layout, and whether you see the changes, the other file or this project.

## Merge another copy

<!-- help
menu/file/project/Merge another copy…
-->

Two people changed a copy of the same project? Choose **File ▸ Merge another copy…** and the other file.

1. Press **Choose the common version…** and give the file both copies come from. With it, Electura can tell who
   changed what. Without it, every difference is a choice.
2. What only one of you changed is taken over by itself.
3. Where both changed the same thing, choose **Yours** or **Theirs**.
4. Look at the **Result**, and at *New findings of the checks* in the list: that is what the merge made worse.
5. Press **Merge**.

`Ctrl+Z` brings back your project as it was.

## Versions and GitHub

<!-- help
menu/file/project/Versions and GitHub…
dialog/repository
-->

**File ▸ Versions and GitHub…** is in the desktop app only. It keeps versions of your project in a git repository, so
that you can go back to any of them and work with others. It needs the program `git`; the window says so when it is
missing.

### Keep versions

1. Save the project in a folder of its own.
2. Open the window and press **Begin a repository here…**.
3. Say in a few words what changed, and press **Commit**. That is a version. It is on your computer only.

**Versions** lists them all. **Compare with now** shows what changed since. **Go back to this version** brings the
project back as it was then; undo takes that back.

### Work with others

1. Make an empty repository on GitHub.
2. Press **Connect to GitHub…** and give its address.
3. Sign in with an access token. The window says how to make one. It is kept in the key store of your computer.
4. **Push** sends your versions. Nothing is sent before you press it.

**Look for new versions** asks what others have pushed, and **Get** brings it in. When both of you went on, you get the
window of [Merge another copy](#merge-another-copy).

**Copy a repository from GitHub…** begins with a project that is there already.

Every version says who made it, and everyone who can see the repository sees that. GitHub has an address for you that
does not show your own; the window says where.

**Branches** let you try something without touching the rest. Choose one, or make a new one, under **Branch**.
