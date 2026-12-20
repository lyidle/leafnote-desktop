<h1 align="center"><img src="cover-en.svg" width="100%" alt="LeafNote · Local Markdown notes and desktop stickies"></h1>

<p align="center">
  <a href="../README.md">简体中文</a> · <strong>English</strong> · <a href="README_JA.md">日本語</a>
</p>

<p align="center">
  A native Markdown editor for Windows and macOS.<br>
  Open any note as a sticky note. Edits appear in both windows as you type.
</p>

<p align="center"><img src="badges.svg" width="376" alt="Windows · macOS · Rust · GPLv3"></p>

<p align="center">
  <a href="#languages">Languages</a> ·
  <a href="#app">App</a> ·
  <a href="#sticky-notes">Sticky notes</a> ·
  <a href="#files-and-search">Files and search</a> ·
  <a href="#shortcuts">Shortcuts</a> ·
  <a href="#installation">Installation</a> ·
  <a href="#data-safety">Data safety</a>
</p>

![The LeafNote main window in English, with the notebook sidebar and Markdown editor](en.png)

## Languages

**LeafNote** (English) · **リーフノート** (Japanese) · **墨页** (Simplified Chinese)

The default **System** option matches the app and setup wizard to your system language. It recognizes regional variants of English, Japanese and Chinese and falls back to Simplified Chinese for other languages.

Setup follows the system appearance. Choose a language beside the step heading. In the main window or a sticky note, use the language icon on the title bar or open **Settings → General → UI language**. To switch to **English** from Chinese, go to **设置 → 通用 → 界面语言**. From Japanese, go to **設定 → 一般 → 表示言語**.

Changing the language affects the interface, including all open sticky notes. Your file names, Markdown, custom labels, license text, file extensions and default apps stay the same. System dialogs follow the operating system.

## App

Choose **Open folder** to use an existing folder as your notebook. Your files stay where they are. Open notes in tabs and switch views as you write.

| View | What you can do | Windows | macOS |
| --- | --- | --- | --- |
| **Edit** | Work directly with the Markdown source. | `Ctrl+1` | `Cmd+1` |
| **Live preview** | Edit formatted text. Move the cursor into a phrase to reveal its markup. | `Ctrl+2` | `Cmd+2` |
| **Preview** | Read, copy text and follow links without editing. | `Ctrl+3` | `Cmd+3` |

In **Live preview**, click a checkbox to complete a task, press **Enter** to continue a list, or double-click `TIP` in a callout to change its type. LeafNote also supports tables, code blocks and nested lists. Rendering is limited for math, flowcharts and arbitrary HTML.

Click an image to open the **Gallery** and browse, zoom or rotate images. Remote images are off by default. If you enable **Allow remote images** in **Settings → General**, viewing them sends requests to their hosts.

## Sticky notes

On Windows, click **New sticky note** beside the app name at the top left of the main window, even while Settings is open. Drag the empty part of the title bar to move the window. On macOS the title stays centered and the window controls stay on the left. Each sticky note shows its title in the center, with buttons to return to the main window and toggle the pin on the left.

Choose **Open current note as a sticky note** to keep a checklist on your desktop. You can close the main window and keep editing the same file in the sticky note.

Sticky notes stay on top by default. Click the pin to change this for one note. Drag a note to the left, right or top edge of the screen and move the pointer away to collapse it into a strip. Hover over the strip to expand the note. Drag the note away from the edge to undock it.

Adjust the strip in **Settings → General**. Give sticky notes their own palette or match the main window in **Settings → Theme colors**.

Choose from 17 presets or create a palette from one seed color. Preview both light and dark versions before saving. Use HEX, HSB or RGB to enter the color, then adjust the tone and contrast. Save and share palettes as JSON files.

![A sticky note in English](en-sticky.png)

## Files and search

Browse UTF-8 files (`.md`, `.markdown`, `.mdown`, `.mkd`, `.txt`) in the sidebar or choose **Open** in a sticky note. Press **Esc** to return to the sticky note.

- **Organize** — Switch between **Details** and **Tiles**. Choose **Custom** to reorder items by dragging. Right-click to create a folder, rename an item or copy its path.
- **Move** — Drop an item on the center of a folder to move it inside, or on the path at the top to move it up one level. Open tabs and sticky notes follow the move. Relative links stay unchanged, so move the folder containing both notes and attachments.
- **Copy** — Hold **Ctrl** on Windows or **Option** on macOS as you drop. Save first, since LeafNote copies the version on disk. Change drag behavior in **Settings → File handling**.
- **Search** — Results include matches in file names and relative paths. Select **Also search note contents** to include full text. LeafNote builds the index in the background.

## Shortcuts

| Action | Windows | macOS |
| --- | --- | --- |
| New note | `Ctrl+N` | `Cmd+N` |
| Open folder | `Ctrl+Shift+O` | `Cmd+Shift+O` |
| Search notes | `Ctrl+P` | `Cmd+P` |
| Find in note | `Ctrl+F` | `Cmd+F` |
| New sticky note | `Ctrl+Shift+N` | `Cmd+Shift+N` |
| Open current note as a sticky note | `Ctrl+Shift+M` | `Cmd+Shift+M` |
| Toggle always on top | `Ctrl+Shift+P` | `Cmd+Shift+P` |
| Save a copy | `Ctrl+Shift+S` | `Cmd+Shift+S` |
| Settings | `Ctrl+,` | `Cmd+,` |

Search, change or reset shortcuts in **Settings → Shortcuts**. If a key combination conflicts with another command, LeafNote keeps the original shortcut.

## Installation

LeafNote is preparing for its first release. Local builds are in `dist/` alongside `LeafNote-Source.zip` and `SHA256SUMS.txt`. The [build and packaging guide](build.md) is in Chinese.

On Windows, run [`.\scripts\dev.ps1`](../scripts/dev.ps1) at the repository root to open an existing build. Add `-Sticky` for a sticky note. On a fresh checkout or after editing the source, close the development windows and run `.\scripts\dev.ps1 -Build`. Development data stays in `local/dev-data` by default.

| Platform | Build targets |
| --- | --- |
| Windows 10 22H2 and Windows 11 | x64 and ARM64, plus x86 for Windows 10 22H2 |
| macOS 12 or later | Apple silicon (arm64) and Intel (x86_64) |

- **Installer** — Run the setup executable on Windows or open `LeafNote Setup.app` on macOS. The wizard installs LeafNote for your account. Choose a parent folder for the program and another for app data. To use an existing notebook, select its folder directly. The default notebook is the `Notes` folder inside the initial data location.
- **Portable** — Extract the portable ZIP to a writable folder and run `LeafNote.exe` or `LeafNote.app`. Keep `data/portable.flag` in place.

**Keep installed and portable copies in separate folders.** To update an installed copy, open a newer installer for the same architecture and choose **Upgrade**. Your notebook, settings and login preferences stay in place. Setup blocks reinstalls of the same version, downgrades and upgrades with multiple installations detected. Extract portable updates into an empty folder.

Save your notes and sticky notes before upgrading or uninstalling. If LeafNote is still running, you can cancel or choose **Force quit and continue**. Force quitting closes the selected copy and may discard unsaved changes.

If both `.leafnote-install.json` and `data/portable.flag` exist, LeafNote stops before opening a notebook or uninstalling. Back up both copies and move the portable `data` folder out of the installation folder. If the application was replaced, keep that replacement and restore the exact original executable or app bundle from a trusted backup. Uninstall checks the original digest. If the original is unavailable, keep the record and install in a separate folder.

**Start at login** offers **Off**, **Normal** and **High priority** in both the wizard and **Settings → General**. The default is **Off**. Choose which files open in LeafNote under **Settings → File types**.

**Select all Markdown** covers `.md`, `.markdown`, `.mdown` and `.mkd`. Select `.txt` separately. These settings determine which app opens each type of file when you double-click it. Your files and extensions stay unchanged. Windows may ask you to confirm in Default apps. macOS groups extensions by document type. LeafNote checks your selection again when you return.

Windows requires Direct3D 11 and DirectWrite. Testing so far covers the native x64 build and the x86 build under WOW64, both on Windows 11 x64.

Local Windows builds are unsigned. Mac builds use ad hoc signatures and have not been notarized by Apple. Your system may warn you or block the app. Use a trusted source and verify the package against `SHA256SUMS.txt` when provided.

## Data safety

In **Settings → Data & index**, choose **Change** beside **Current notebook** to switch folders. Under **App data and settings**, choose a parent folder for a new or empty `LeafNote Data` directory. Confirm to save your current settings there. The notebook stays where it is. Keep `profile-location.json` in the original data folder. Back up external notebooks and the active settings separately. Re-select locations when moving to a different computer.

**Auto-save** is on by default. It writes to the original file about a second after you stop typing. If another app changes the file, choose **Save a copy** before reloading to preserve your edits.

**Long notes** load in sections of about 96 KiB. Save before switching sections. LeafNote preserves the rest of the file and its line endings. Character counts, **Select all** and **Undo** apply only to the current section.

> [!WARNING]
> **Deletion is permanent and bypasses the Recycle Bin or Trash.** Deleting a folder removes everything inside, including non-note files.
>
> Deleting a single note may also remove pasted images from the `assets` folder next to it. LeafNote keeps images referenced by other notes in the notebook or by open documents. It cannot detect links in closed files outside the notebook. Back up shared images first.

### Back up or move your notes

1. Open **Settings → Data & index** to locate **Current notebook** and **App data and settings**. Save your work and close all windows, including sticky notes.
2. Back up `Notes/` in the initial data folder and `settings.json` in the active settings folder. If the portable copy uses its default data folder, you can copy the whole folder. **Back up external notebooks and images separately.**
3. When moving between computers, use the build for the destination platform. Restore the files with LeafNote closed. Reopen any external notebooks and check your notes and images before removing the originals. You can rebuild the index in **Settings → Data & index**.

Type or paste a folder path, or use the folder picker on the right. The setup completion page lets you copy each path or open the folder.

The first time you close the main window, choose whether to quit or keep notes and sticky windows open in the background. Change this under **Settings → General**. Click the Windows tray icon to restore the window. Right-click it or click the Mac menu bar icon for a new sticky note, settings or quit.

To remove an installed copy, use **Settings → About → Uninstall wizard** or open `Uninstall.exe` on Windows or `Uninstall.app` on Mac in the installation folder. Removing program files also removes system integration. Clear the program checkbox to clean individual items. Settings, search indexes and logs are optional. Notes and attachments are always preserved.

## Source and license

[Development](../scripts/dev.ps1) · [Build packages](../scripts/package/all.ps1) · [Verify packages](../scripts/package/verify-release.ps1) · [Measurements](performance.md) · [Maintenance](../AGENTS.md)

LeafNote uses Rust and GPUI for the app, sticky notes, gallery and setup wizard. No WebView or separate database is required. Browse the [source code](../src/) or the [source map](../sourcemap/INDEX.md) (in Chinese).

LeafNote is licensed under [GNU GPL version 3](../LICENSE) (`GPL-3.0-only`). The app and installer use [LXGW WenKai Regular](https://github.com/lxgw/LxgwWenKai) under the [SIL Open Font License](../assets/OFL.txt). Use **Settings → About** to read the GPLv3 and font licenses or export the complete offline notices for the project, fonts, icons and dependencies.
