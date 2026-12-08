<h1 align="center">
  <img src="data/io.github.graphit.svg" width="96" alt=""><br>
  Graphit
</h1>

<p align="center">
  <strong>Pen-first note-taking for Linux tablets and convertibles.</strong><br>
  Handwriting, PDF annotation and Xournal++ files, in a fast native GTK4 app.
</p>

<p align="center">
  <a href="https://github.com/LaserFocus007/graphit/releases/latest"><img src="https://img.shields.io/github/v/release/LaserFocus007/graphit?color=1a5fd0&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/LaserFocus007/graphit?color=555" alt="License: GPL-3.0"></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-555" alt="Platform: Linux and Windows">
  <img src="https://img.shields.io/badge/built%20with-Rust%20%2B%20GTK4-555" alt="Built with Rust and GTK4">
</p>

<p align="center">
  <img src="docs/screenshots/notes.png" width="820" alt="A lecture PDF with handwritten annotations in Graphit">
</p>

Graphit opens your existing Xournal++ notebooks and PDFs, keeps up with the pen and stays out of the way while you write. Rendering runs on the GPU, so scrolling and zooming stay smooth even in long lecture scripts. An optional study companion built on [Claude Code](https://claude.com/claude-code) can explain your notes right on the page.

## Features

**Writing**
- Low-latency ink with stroke prediction, pressure curves, pressure calibration and optional pencil-style tilt shading
- Hold the pen still to straighten a line, or let rough sketches snap into clean lines, circles, rectangles and triangles. One undo brings back your freehand stroke
- Shape tool with lines, arrows, rectangles and ellipses
- Highlighter that snaps to the text lines of a PDF
- Lasso selection, text boxes, images, an insert-space tool and an eyedropper

**Pen and touch**
- Palm rejection: rest your hand on the screen while fingers pan and zoom, with smooth kinetic scrolling
- Compact radial menu at the pen tip with colors, pen, undo, redo, insert space and Ask Claude
- Mouse works like in a PDF reader: drag over text to select it, copy, highlight or ask about it, drag anywhere else to pan. Mouse and pen each keep their own tool
- Configurable pen buttons and eraser end
- Laser pointer with a glowing trail for presenting, gone as soon as the pen leaves the screen

**Screenshots that fit the page**
- Pasted screenshots lose their white or black background, so the paper and your notes show through
- On dark paper they are recolored to match, while photos keep their colors

**Documents**
- Opens and saves Xournal++ `.xopp` files as they are, no conversion
- Annotate PDFs and export the result back to PDF
- Follows PDF links: click a reference to jump there and the target line lights up; a Back button or Alt+Left returns
- Tabs, plus two reading panes for keeping a script next to your notes
- Page sidebar with thumbnails for moving and deleting pages
- Graph, ruled, lined, dotted and plain paper, and dark paper for late nights
- Finds a background PDF again after you moved or renamed it
- Translates a PDF into German at the press of a key (F7), set in the same places with the same layout; figures and formulas stay as they are. A page is translated once you stay on it for three seconds, and only once: afterwards it comes from the cache

**Library**
- Folder-based start page with recent notes and page previews
- Search across all your notes, and find text inside the open document
- Remembers where you stopped reading in every file
- Opens files from GNOME Online Accounts such as Google Drive

## Screenshots

<p align="center">
  <img src="docs/screenshots/pasted-screenshots.png" width="900" alt="A screenshot with white background, pasted on graph paper without its background, and the same note on dark paper">
</p>

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/shapes.png" alt="A rough hand-drawn triangle and the clean triangle after lifting the pen"></td>
    <td width="50%"><img src="docs/screenshots/radial-menu.png" alt="The radial menu with tools and colors around the pen tip"></td>
  </tr>
  <tr>
    <td><strong>Shapes clean themselves up</strong> when you lift the pen.</td>
    <td><strong>Everything at the pen tip.</strong> Colors, pen, undo and redo without reaching for the toolbar.</td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/library.png" alt="The library with recently opened notes and course folders"></td>
    <td width="50%"><img src="docs/screenshots/dark-split.png" alt="Dark paper with a second document open in a reading pane"></td>
  </tr>
  <tr>
    <td><strong>A library of your folders</strong>, with previews and search across all notes.</td>
    <td><strong>Dark paper and reading panes</strong> for working with a script and your notes side by side.</td>
  </tr>
</table>

## Study companion

Press <kbd>Esc</kbd> and ask. Claude sees the page you are on and answers next to your work, with typeset formulas. Each course folder keeps its own conversation. This part is optional and needs [Claude Code](https://claude.com/claude-code) with your own account.

<p align="center">
  <img src="docs/screenshots/focus.png" width="820" alt="The focus design: a search bar at the top and a card with the answer below">
</p>

- **Two window designs.** A classic chat window, or a focus design with a search bar and only the answer to your last question. Hold <kbd>Tab</kbd> to see through either one to the text underneath.
- **Ask any way you like.** Type, write the question with the pen, attach an image, or circle a spot on the page.
- **Walkthroughs that point.** Claude circles, underlines and frames the exact spot it explains, step by step. Formulas are taken apart term by term with colored boxes.
- **Lecture mode.** Pick basic understanding, deep theory, exam prep or a quick overview, and go through a script section by section. Steps can ask you to think first, and a simpler step appears when you get stuck.
- **Learn actively.** Quizzes, exercises with feedback on your own handwriting, and interactive plots with sliders. Shaky topics come back for review.
- **Writes into your notes.** Filled-in tables, formulas and sketches land on the page, undoable in one step.
- **Past exams and reading aloud.** Finds matching questions in your old exams, and reads answers with natural offline voices in English and German.

<table>
  <tr>
    <td width="50%"><img src="docs/screenshots/walkthrough.png" alt="A walkthrough card next to a circled formula"></td>
    <td width="50%"><img src="docs/screenshots/quiz.png" alt="A multiple-choice quiz on the page"></td>
  </tr>
  <tr>
    <td width="50%"><img src="docs/screenshots/interactive-plot.png" alt="An interactive plot with a slider"></td>
    <td width="50%"><img src="docs/screenshots/ask-claude.png" alt="Claude answering a question with a typeset formula in the classic window"></td>
  </tr>
</table>

## Install

### Linux

Graphit runs on Linux Mint 22, Ubuntu 24.04 and newer. Download the `.deb` from the [latest release](https://github.com/LaserFocus007/graphit/releases/latest), then run:

```sh
sudo apt install ./graphit_*_amd64.deb
```

### Windows

Graphit runs on Windows 10 and 11 (64-bit). Download `Graphit-Setup-<version>.exe` from the [releases](https://github.com/LaserFocus007/graphit/releases) and run it. It installs for your user without admin rights, adds Graphit to the Start menu and opens `.xopp` files. Uninstall it under **Settings → Apps**.

The installer is not code-signed, so Windows SmartScreen warns on the first start: click **More info → Run anyway**. A portable `.zip` is there as well: unpack it and start `Graphit\bin\graphit.exe`.

### First steps

On first launch, choose your notes folder. The interface is available in English and German under **Settings → General**. Graphit tells you when a new release is out.

| Optional | What it needs |
|---|---|
| Study companion | [Claude Code](https://claude.com/claude-code), installed and signed in with your own account |
| Formulas in answers | `pdflatex` and `pandoc`, installed as recommended packages |
| Natural reading voice | **Settings → General → Read aloud → Install**, about 250 MB for English and German |

Graphit works fully as a note-taking app without any of these.

<details>
<summary><strong>Optional helpers on Windows</strong></summary>

On Windows, Graphit sets up the study companion and formulas for you: tick **Install Claude Code** and **Typeset formulas** in the setup, or press **Install** later on Graphit's welcome page or under **Settings → AI → Optional helpers**. Then press **Sign in**: Claude Code opens your browser, where you sign in with your Claude account. No terminal needed.

- **Claude Code** comes from the official installer on claude.ai and lands in `%USERPROFILE%\.local\bin`. Graphit uses this `claude.exe`, not the one inside the Claude desktop app.
- **Formulas** need MiKTeX and pandoc, about 250 MB, installed through winget for your user. Graphit lets MiKTeX fetch missing packages on its own and leaves your MiKTeX settings alone.
- **Reading aloud** works without setup through the Windows voices. A German voice can be added under **Windows Settings → Time & language → Speech**. The natural voices install from Graphit's settings as on Linux.

By hand instead: `irm https://claude.ai/install.ps1 | iex` and `claude auth login` for Claude Code, `winget install MiKTeX.MiKTeX JohnMacFarlane.Pandoc` for formulas.
</details>

## Keyboard shortcuts

| Keys | Action |
|---|---|
| <kbd>P</kbd> <kbd>H</kbd> <kbd>E</kbd> <kbd>S</kbd> <kbd>R</kbd> <kbd>T</kbd> | Pen, highlighter, eraser, selection, shapes, text |
| <kbd>Space</kbd> | Pan the page |
| <kbd>Ctrl</kbd>+<kbd>L</kbd> / <kbd>Ctrl</kbd>+<kbd>F</kbd> | Library / find in document |
| <kbd>F8</kbd> / <kbd>F9</kbd> | Reading pane / page sidebar |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd> | Dark mode: paper and interface |
| <kbd>Ctrl</kbd>+<kbd>E</kbd> | Export as PDF |
| <kbd>F7</kbd> | Translate the document, press again for the original |
| <kbd>Esc</kbd> | Open or close the study companion |
| Hold <kbd>Tab</kbd> | See through the companion window |
| <kbd>←</kbd> <kbd>→</kbd> | Previous and next walkthrough card |

## Privacy

Your notes stay on your computer. Graphit sends data in two cases only:

- When you use the study companion, Claude Code receives the context for that request under your own account.
- At most once a day, Graphit asks GitHub whether a newer release exists, which reveals your IP address to GitHub. Turn this off under **Settings → General**.

## Known limitations

- Packages are built for x86-64 Debian and Ubuntu based systems. Other distributions need a build from source.
- Graphit is developed and tested on a GNOME Wayland convertible. Other pens and desktops should work, but are tested less.
- Windows support is new and tested less than Linux. Opening files from GNOME Online Accounts is Linux-only; on Windows, a OneDrive or Google Drive folder works like any other folder.

## Build from source

```sh
sudo apt install build-essential dpkg-dev libgtk-4-dev libadwaita-1-dev libpoppler-glib-dev
cargo build --release
./packaging/build-deb.sh
```

On Windows, Graphit builds in MSYS2; see [PORTING.md](PORTING.md#build-on-windows).

## License

[GPL-3.0](LICENSE). Graphit is an independent project and is not affiliated with Xournal++ or Anthropic.
