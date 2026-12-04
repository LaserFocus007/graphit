# Windows port (target: 0.2.0)

Goal: one code base and one release with two downloads, the Linux `.deb` and a Windows build. Linux must never break because of Windows work. Everything here happens on the `windows` branch until Windows runs well, then it is merged into `main` for 0.2.0.

## Start here (new Claude Code session on Windows)

State: the `windows` branch contains everything up to release 0.1.18 plus the Windows work below. It has been built, installed and run on a Windows 11 laptop (first session on Windows, see "Done on Windows"). Mouse, pen and touch input still need a test by hand.

1. Read `CLAUDE.md` first: language, privacy and commit rules apply here too. Before the first commit, check that the repo-local identity is set (`git config user.email` must be `graphit@users.noreply.github.com`).
2. Build environment: GTK, poppler and Rust live in MSYS2 (`C:\msys64`, UCRT64). Claude Code's Bash tool runs Git Bash, which does not have them. Run build commands through MSYS2, for example:
   ```sh
   MSYSTEM=UCRT64 /c/msys64/usr/bin/bash -lc 'cd /c/path/to/graphit && cargo build --release'
   ```
   Change into the folder inside the command: `CHERE_INVOKING=1` does not survive the start from Git Bash, the login shell then starts in the MSYS2 home folder. Stop a running `graphit.exe` before building, Windows cannot overwrite a running program.
   Automated clicks (computer use) do not reach GTK4 windows; keyboard input does. Test mouse and pen by hand with the maintainer.
3. Work through "To test on the Windows device" with the maintainer, pen first. Ask before larger changes.
4. Keep `main` and `windows` in sync: Linux releases happen on `main`. Merge `main` into `windows` regularly, never the other way round until 0.2.0.
5. For 0.2.0: merge `windows` into `main`, then release with both downloads (`.deb` and the Windows zip or installer).

## Done on Linux

- `src/platform.rs`: helper processes start without a console window on Windows (`platform::command`), and processes are killed with `taskkill /T` instead of `kill`.
- Claude Code: on Windows only the real `claude.exe` is used (native installer in `%USERPROFILE%\.local\bin`, or on `PATH`). An npm `claude.cmd` wrapper cannot take the long prompt arguments safely, so it is ignored.
- `pdflatex` and `pandoc` start through `platform::command`.
- Reading aloud on Windows: Piper writes a WAV file and PowerShell plays it (no `aplay`). Without Piper the built-in Windows voice (System.Speech) speaks, in the text's language if such a voice is installed. Voices install with `tools/install-voice.ps1` into Graphit's data folder.
- Release builds on Windows have no console window (`windows_subsystem = "windows"`), debug builds keep it for log output.
- `packaging/windows/bundle.sh` builds a portable folder with the GTK runtime and zips it.
- CI (`.github/workflows/build.yml`) builds and tests Linux and Windows on every push.

## Done on Windows

- **Installer** (`packaging/windows/graphit.iss`, Inno Setup): per user without admin rights, Start menu entry, optional desktop icon, `.xopp` association, Graphit under "Open with" for PDFs, uninstaller. English and German. `bundle.sh` builds it after the zip when Inno Setup is installed.
- **Icon and version info** in `graphit.exe` (`build.rs` with `windres`, Windows only; `packaging/windows/graphit.ico` is made from `data/io.github.graphit.svg`). GTK takes the taskbar icon from it.
- **Window title** on Windows is the document name ("skript – Graphit") instead of "graphit.exe" (`Win::set_system_title`).
- **Paths without `\\?\`**: `std::fs::canonicalize` returns `\\?\C:\…` on Windows, which ended up in saved `.xopp` files and in the recent list. `platform::canonical` strips it.
- **Formulas**: `latex.rs` built `file://C:\…` URIs by hand, which poppler rejects. Now `glib::filename_to_uri`, as in `index.rs`. Verified with MiKTeX and pandoc: all formula tests pass.
- **Companion data folder**: `store_key` left `C:\…` absolute, so `join()` would have put the companion's files into the course folder itself. Fixed with a test.
- **Update check**: needs the GIO TLS module from `glib-networking`, now bundled (`lib/gio/modules`). Pre-release versions (`0.2.0-beta.1`) now compare correctly, so beta users hear about 0.2.0.
- **Helpers without a terminal** (`src/helpers.rs`): Claude Code (official installer, then `claude auth login` in its own console window, which signs in through the browser) and formulas (MiKTeX and pandoc through `winget --scope user`, then one warm-up run of pdflatex with a long time limit, because MiKTeX builds formats and fonts on its first run). Buttons on the welcome page and under Settings → AI, checkboxes in the setup, which runs `graphit --install-helper claude|formulas`. `platform::tool` also looks in the install folders, so a fresh install works without restarting Graphit. pdflatex from MiKTeX gets `-enable-installer`: missing packages load without the confirmation nobody would see, and the user's MiKTeX setting stays untouched. Claude Code needs no Git for Windows, it falls back to PowerShell.
- **CI release**: a pushed tag `vX.Y.Z` creates the GitHub release with the `.deb`, the installer and the zip; notes come from the annotated tag message. Tags with a suffix become pre-releases without the `.deb`.

Data and settings use glib's folders, which map to `%LOCALAPPDATA%` and friends on Windows without code changes.

## Build on Windows

1. Install MSYS2 from msys2.org and open the **MSYS2 UCRT64** shell.
2. Install the toolchain and libraries:
   ```sh
   pacman -S --needed git zip mingw-w64-ucrt-x86_64-{gtk4,libadwaita,poppler,rust,pkgconf,gcc,adwaita-icon-theme,glib-networking}
   ```
   For the installer also Inno Setup 6: `winget install JRSoftware.InnoSetup`.
3. `git clone https://github.com/LaserFocus007/graphit && cd graphit && git switch windows`
4. Quick run during development: `cargo run --release -- <file.xopp>`
5. Package: `sh packaging/windows/bundle.sh` builds `dist/Graphit` (start `dist/Graphit/bin/graphit.exe`), the zip and `dist/Graphit-Setup-<version>.exe`.

Optional helpers on Windows install from Graphit itself (see above). By hand: Claude Code with `irm https://claude.ai/install.ps1 | iex` and `claude auth login`, formulas with `winget install MiKTeX.MiKTeX JohnMacFarlane.Pandoc`.

## To test on the Windows device

Most important first. The pen is the biggest risk because GTK talks to a different input API on Windows.

- [ ] Pen: pressure, tilt, eraser end, barrel buttons, hover cursor, low latency
- [ ] Palm rejection and two-finger pan and zoom on the touchscreen
- [ ] Mouse: text selection on PDFs, text bar, pan, right click opens the radial menu, PDF links
- [x] Open `.xopp` files made on Linux: a `/home/…` PDF path is found again next to the file
- [ ] Open `.xopp` files made on Windows on Linux (background PDF path is `C:\…`)
- [x] PDF rendering and fonts, PDF export (native save dialog)
- [x] Drawing, lasso and insert space through `GRAPHIT_SELFTEST=pdfspace`, saving `.xopp`
- [ ] Pasting screenshots from the clipboard (transparent background)
- [x] Study companion: `claude.exe` found and started without a console, errors shown (not signed in during the test)
- [x] Installing Claude Code and formulas from Graphit and from the setup (pandoc removed and installed again; MiKTeX found outside the PATH)
- [ ] Signing in to Claude Code with the button (needs a Claude account)
- [ ] Study companion signed in: answers stream, walkthrough cards, Esc
- [x] Formulas with MiKTeX and pandoc (tests pass)
- [x] Reading aloud with the system voice (System.Speech); Piper download URLs resolve
- [ ] Natural voices installed from the settings
- [x] Opening a file while Graphit runs: handed to the running instance, no second process
- [x] Dark paper, page sidebar, find in document, welcome dialog with native folder picker
- [ ] Library thumbnails, search across notes, tabs, reading panes
- [x] Installer: install, upgrade over an older version, uninstall

## Still open

- **Code signing.** The installer is unsigned, SmartScreen warns once ("More info → Run anyway"). A certificate costs money, so it stays unsigned for now.
- **Cache folder.** glib's `user_cache_dir()` is `%LOCALAPPDATA%\Microsoft\Windows\INetCache` on Windows. The cache (tiles, LaTeX work folders, `crash.log`) works there, but `crash.log` is hard to find and Disk Cleanup may empty the folder.
- **D-Bus warning.** GLib logs "win32 session dbus binary not found" at start. Single instance still works, so it is only noise.
- **Online accounts.** GNOME Online Accounts (`src/drive.rs`) do not exist on Windows. The code only recognizes gvfs paths, so it simply stays inactive. A OneDrive or Google Drive desktop folder works as a normal folder.
- **On-screen keyboard.** `claude.rs` toggles the GNOME screen keyboard through a GSettings schema that is missing on Windows. The lookup is guarded, so nothing happens there. Windows shows its touch keyboard by itself.
- **Pen latency tools** in `tools/` are Linux-only and not part of the Windows build.
- **UI language.** New installs start in English on every platform (`language=en`). Following the system language on first start would suit German Windows users.
