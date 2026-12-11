# Desktop application

Codabra's desktop application does what the command line does, with a view of
the whole application: start a project, see its models, endpoints and functions
on a canvas, edit the specification with live checking, then generate, start and
build its targets. It works on the same files as the command line: you can
switch between the two at any time.

## Installing

The desktop application is a separate download, for Linux (x64, arm64), macOS
and Windows:

```sh
curl -fsSL https://github.com/ndnci/codabra/releases/latest/download/install.sh | sh -s -- --desktop
```

On Windows, in PowerShell:

```powershell
$env:CODABRA_DESKTOP=1; irm https://github.com/ndnci/codabra/releases/latest/download/install.ps1 | iex
```

It installs `codabra-desktop` next to `codabra`, and on Linux an entry in the
applications menu. `codabra upgrade` keeps it up to date with the command line.

Start it from the menu, or from a terminal:

```sh
codabra ui          # the project of the current directory, or the list of projects
codabra-desktop DIR # the project in DIR
```

On Linux it needs a graphical session (Wayland or X11) and the usual system
libraries: `libxkbcommon`, `libwayland-client`, `libxcb`, `fontconfig`,
`freetype` and a Vulkan driver, present on desktop distributions.

## Projects

The first screen lists the projects opened recently, opens a project folder with
**Open a project**, and starts a new one: a name, a folder, the targets to
generate and the features to turn on (`auth` always is). Creating writes the
same files as [`codabra create`](/cli/commands#starting-a-project), then
generates every target.

![The list of projects and the new project form](/desktop/home.png)

A Codabra 0.2 project is [migrated](/format/migrate) when it opens; the
application says what changed.

## Overview

**Overview** draws the application as a graph: each API with its endpoints, each
model with its fields, and each function with what starts it. Lines show which
API serves a model, the references between models, what a function reads or
writes, and which event starts it.

![The overview of a blog, with the Post model selected](/desktop/overview.png)

- Drag a box to move it; drag the background to move the view. Positions are
  kept in `.codabra/layout.json`.
- Zoom with the toolbar, or with the wheel while holding Ctrl (⌘ on macOS);
  **Fit** shows everything, and the last button lays the graph out again.
- Click a box to see its details and connections, and **Edit in the
  specification** to open the file at the line that defines it.

When the specification has problems, the overview keeps its last valid state and
says so.

## Files

**Files** lists `codabra.yml` and the specification files, and edits them with
YAML highlighting. The project is checked as you type, unsaved changes included:
lines with a problem are marked, the problems are listed under the editor, and a
click on one opens its file at its line. Ctrl+S (⌘S) saves the file; closing the
window saves everything.

![The editor with a problem on line 20](/desktop/editor.png)

Changes made to the files by another program are picked up when the file has no
unsaved changes.

## Targets

**Targets** shows the project's targets with their pack, port, database and
output folder. **Generate** writes a target ([Generating](/format/generate));
when files edited by hand would be overwritten, it lists them and offers to
overwrite them. **Start** runs [`codabra dev`](/cli/commands#running-a-target)
and **Build the image** runs `codabra build`, with their output in the log
panel; **Open in the browser** opens the running application. **Add a target**
adds a pack to `codabra.yml` and generates it.

## Shortcuts

| Shortcut (⌘ on macOS)  | Action                   |
| ---------------------- | ------------------------ |
| Ctrl+O                 | Open a project           |
| Ctrl+N                 | New project              |
| Ctrl+1, Ctrl+2, Ctrl+3 | Overview, Files, Targets |
| Ctrl+S                 | Save the file            |
| Ctrl+Z, Ctrl+Shift+Z   | Undo, redo               |
| Ctrl+/                 | Comment or uncomment     |
| Tab, Shift+Tab         | Indent, outdent          |
| Ctrl+Q                 | Quit                     |
