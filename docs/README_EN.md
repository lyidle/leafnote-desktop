<h1 align="center"><img src="cover-en.svg" width="100%" alt="LeafNote · Local Markdown notes and desktop stickies"></h1>

<p align="center">
  <a href="../README.md">简体中文</a> · <strong>English</strong> · <a href="README_JA.md">日本語</a>
</p>

<p align="center">
  A native Markdown editor for Windows, macOS and Linux.<br>
  Open any note as a sticky note. Edits appear in both windows as you type.
</p>

<p align="center"><img src="badges.svg" width="450" alt="Windows · macOS · Linux · Rust · GPUI · GPLv3"></p>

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

## Platforms and plugins

The desktop repository includes the Linux package builder and a separate HarmonyOS PC target with ArkUI and a Rust core. See [platform builds](build.md). For Android, iOS and HarmonyOS phones, see [leafnote-mobile](https://github.com/lyidle/leafnote-mobile).

Open the plugin center in Settings to browse, preview and subscribe to note templates. Enable each template in the installed list before use. [Create and submit a template](plugins.md).

## Languages

**LeafNote** (English) · **リーフノート** (Japanese) · **墨页** (Simplified Chinese)

The default **System** option matches the app and setup wizard to your system language. It recognizes regional variants of English, Japanese and Chinese and falls back to Simplified Chinese for other languages.

Setup follows the system appearance. Choose a language beside the step heading. Use the language button in the main window. Sticky notes have a light and dark mode button and use icons to create and open notes. Choosing **English** updates all open windows.

Changing the language affects the interface, including all open sticky notes. Your file names, Markdown, custom labels, license text, file extensions and default apps stay the same. System dialogs follow the operating system.

File and folder dialogs use the system picker. In a fenced code block, press Ctrl+A (Command+A on Mac) to select the code, then repeat to select the loaded section. The down arrow leaves the last line of the block. Clicking below the document takes you to the last blank line or adds one if needed.

## App

Choose **Open folder** to use an existing folder as your notebook. Your files stay where they are. Open notes in tabs and switch views as you write.

| View | What you can do | Windows | macOS |
| --- | --- | --- | --- |
| **Edit** | Work directly with the Markdown source. | `Ctrl+1` | `Cmd+1` |
| **Live preview** | Edit formatted text. Move the cursor into a phrase to reveal its markup. | `Ctrl+2` | `Cmd+2` |
| **Preview** | Read, copy text and follow links without editing. | `Ctrl+3` | `Cmd+3` |

In **Live preview**, click a checkbox to complete a task, press **Enter** to continue a list, or double-click `TIP` in a callout to change its type. LeafNote also supports tables, code blocks and nested lists. Rendering is limited for math, flowcharts and arbitrary HTML.

Paste a complete HTML page or other recognizable multiline code on a blank line in **Live preview** to create a fenced block. Use the language selector in its upper-right corner to override automatic detection. One undo removes the paste and its fences. Undoing back to the saved text clears the unsaved indicator.

**Settings → General → Interface animations** applies to the main window and sticky notes. Choose **System**, **On** (default) or **Off**. When you close a note, the save prompt stays in that window. Quitting from the tray or menu bar leaves hidden windows hidden.

Click an image to open the **Gallery** and browse, zoom or rotate images. Remote images are off by default. If you enable **Allow remote images** in **Settings → General**, viewing them sends requests to their hosts.

## Sticky notes

On Windows, click **New sticky note** beside the app name at the top left of the main window, even while Settings is open. Drag the empty part of the title bar to move the window. On macOS the title stays centered and the window controls stay on the left. Each sticky note shows its title in the center, with buttons to return to the main window and toggle the pin on the left.

Choose **Open current note as a sticky note** to keep a checklist on your desktop. You can close the main window and keep editing the same file in the sticky note.

Sticky notes stay on top by default. Click the pin to change this for one note. Drag a note to the left, right or top edge of the screen and move the pointer away to collapse it into a strip. Hover over the strip to expand the note. Drag the note away from the edge to undock it.

Adjust the strip in **Settings → General**. In **Settings → Appearance**, **Link styles** is on by default. It synchronizes colors, text and spacing, callouts and code styles. Turn it off to edit each window style separately. **Copy to sticky note** or **Copy to main window** applies the style once. It leaves notes and opening modes unchanged. Appearance, Callouts and Code style share the System, Light and Dark options. **Sync modes** is on by default, so the main window and sticky notes switch together. In **Code style**, preview changes at the top and adjust block and inline colors below. Cancel keeps your previous colors and mode.

Choose from 17 presets or create a palette from one seed color. In Appearance and Code style, click a palette to apply it or use the pencil on the right to edit it. Preview both light and dark versions before saving. Select a swatch to open the color picker. Drag the hue or color control, or enter HEX, HSB or RGB values. The reset button beside the swatches restores automatic colors for the current mode only. Export one palette or the full collection as JSON. LeafNote, Waveleaf and StackPilot can exchange palettes, including adjustments for both light and dark mode.

![A sticky note in English](en-sticky.png)

## Files and search

Browse folders and UTF-8 Markdown notes in the sidebar or in a sticky note. Use **Open file** to open a UTF-8 `.txt` file directly. Press **Esc** to return to the sticky note.

- **Organize** — Switch between **Details** and **Tiles**. Choose **Custom** to reorder items by dragging. Right-click to create a folder, rename an item or copy its path.
- **Move** — Drop an item on the center of a folder to move it inside, or on the path at the top to move it up one level. Open tabs and sticky notes follow the move. Relative links stay unchanged, so move the folder containing both notes and attachments.
- **Copy** — Hold **Ctrl** on Windows or **Option** on macOS as you drop. Save first, since LeafNote copies the version on disk. Choose the default action in **Settings → File handling** and set the drag modifier under **Shortcuts**.
- **Search** — Results include matches in file names and relative paths. Select **Also search note contents** to include full text. LeafNote builds the index in the background.

## Shortcuts

| Action | Windows | macOS |
| --- | --- | --- |
| New note | `Ctrl+N` | `Cmd+N` |
| Open folder | `Ctrl+Shift+O` | `Cmd+Shift+O` |
| Search notes | `Ctrl+P` | `Cmd+P` |
| Find in note | `Ctrl+F` | `Cmd+F` |
| New sticky note (global) | `Ctrl+Space` | `Control+Shift+Space` |
| Show or hide the main window (global) | `Ctrl+Shift+Z` | `Control+Shift+Z` |
| Show or hide all sticky notes (global) | `Ctrl+Shift+A` | `Control+Shift+A` |
| Open current note as a sticky note | `Ctrl+Shift+M` | `Cmd+Shift+M` |
| Toggle always on top | `Ctrl+Shift+P` | `Cmd+Shift+P` |
| Save a copy | `Ctrl+Shift+S` | `Cmd+Shift+S` |
| Settings | `Ctrl+,` | `Cmd+,` |

Global shortcuts also work in the background. Other commands apply when LeafNote has focus. Click a shortcut to record it in **Settings → Shortcuts**. Use the adjacent icons to clear or restore it. If a key combination conflicts with another command, LeafNote keeps the original shortcut. **Clear all** asks for confirmation, then removes both in-app and global bindings, including commands outside the current filter. **Restore defaults** brings them back. Both actions leave the drag modifier unchanged.

## Installation

LeafNote is preparing for its first release. Local builds are in `dist/` alongside `LeafNote-Source.zip` and `SHA256SUMS.txt`. The [build and packaging guide](build.md) is in Chinese.

On Windows, run [`.\scripts\dev.ps1`](../scripts/dev.ps1) at the repository root. Choose `dev` to build and launch LeafNote or `sticky` for a sticky note. Press P to preview an action. Use `windows-qa` or `linux-qa` for isolated checks. Close the development windows before rebuilding. Normal launches keep local settings. Packaging clears `dist/` and `local/dev-data/`, including any notes stored there.

| Platform | Build targets |
| --- | --- |
| Windows 10 22H2 and Windows 11 | x64 and ARM64, plus x86 for Windows 10 22H2 |
| macOS 12 or later | Apple silicon (arm64) and Intel (x86_64) |

- **Installer** — Run the setup executable on Windows or open `LeafNote Setup.app` on macOS. The wizard installs LeafNote for your account. New installations include a desktop shortcut by default. Windows also adds a Start menu shortcut. You can turn either option off. On Mac, setup creates a Finder alias. The theme updates the tray or menu bar and window icons. Windows also updates desktop, Start menu and accessible pinned shortcuts targeting this copy, although the shell may cache icons. On Mac, the running Dock icon and matching Finder aliases on the desktop and in ~/Applications follow the theme. The app bundle keeps its original icon. If you already have an item with that name, turn off the desktop shortcut and try again. Setup creates `LeafNote` in the parent folder you choose. Installed and portable copies each use their own `data/` next to the executable or `LeafNote.app`. If you select a separate parent for app data, setup uses `LeafNote Data` inside it. To use an existing notebook, select its folder directly. The default notebook is the `Notes` folder inside the initial data location.
- **Portable** — Extract the portable ZIP to a writable folder and run `LeafNote.exe` or `LeafNote.app`. Keep `data/portable.flag` in place.

**Keep installed and portable copies in separate folders.** To update an installed copy, open a newer installer for the same architecture and choose **Upgrade**. Your notebook, settings and login preferences stay in place. Setup blocks reinstalls of the same version, downgrades and upgrades with multiple installations detected. Extract portable updates into an empty folder.

Save your notes and sticky notes before upgrading or uninstalling. If LeafNote is still running, you can cancel or choose **Force quit and continue**. Force quitting closes the selected copy and may discard unsaved changes.

If both `.leafnote-install.json` and `data/portable.flag` exist, LeafNote stops before opening a notebook or uninstalling. Back up both copies and move the portable `data` folder out of the installation folder. If the application was replaced, keep that replacement and restore the exact original executable or app bundle from a trusted backup. Uninstall checks the original digest. If the original is unavailable, keep the record and install in a separate folder.

**Start at login** offers **Off**, **Normal** and **High priority** in both the wizard and **Settings → General**. The default is **Off**. Choose which files open in LeafNote under **Settings → File types**.

**Select all Markdown** covers `.md`, `.markdown`, `.mdown` and `.mkd`. Select `.txt` separately. These settings determine which app opens each type of file when you double-click it. Your files and extensions stay unchanged. Windows may ask you to confirm in Default apps. macOS groups extensions by document type. LeafNote checks your selection again when you return.

Windows requires Direct3D 11 and DirectWrite. Testing so far covers the native x64 build and the x86 build under WOW64, both on Windows 11 x64.

Local Windows builds are unsigned. Mac builds use ad hoc signatures and have not been notarized by Apple. Your system may warn you or block the app. Use a trusted source and verify the package against `SHA256SUMS.txt` when provided.

## Data safety

In **Settings → Storage & migration**, export all preferences or back up a section. The export includes preferences for both windows, paths and file association choices. Back up notes and attachments separately. The index and logs are excluded. Review paths and associations before applying them. To investigate an error, export the log before clearing it.

Under **Local storage**, select a folder for **Current notebook** and apply the change. Under **App data and settings**, choose a parent folder for a new or empty `LeafNote Data` directory. Confirm to save your current settings there. The notebook stays where it is. Keep `profile-location.json` in the original data folder. Back up external notebooks and the active settings separately. Re-select locations when moving to a different computer.

**Auto-save** defaults to off in the main window and on in sticky notes. Change either switch under **Settings → General**. It writes to the original file about a second after you stop typing. If another app changes the file, choose **Save a copy** before reloading to preserve your edits.

**Long notes** load in sections of about 96 KiB. Save before switching sections. LeafNote preserves the rest of the file and its line endings. Character counts, **Select all** and **Undo** apply only to the current section.

Right-click a note and choose **Pin note** to keep it at the top. Choose **Organize notes** at the bottom of the sidebar to [move or delete several notes](library-batch.png). Ctrl-click (⌘-click on Mac) to select individual notes or Shift-click to select a range. Select all applies only to notes in the current folder. Press Esc to leave selection mode.

> [!WARNING]
> **Deletion is permanent and bypasses the Recycle Bin or Trash.** Deleting a folder removes everything inside, including non-note files.
>
> When you delete multiple notes, check the count and file names before confirming. Their images will be kept. When deleting one note, review the images used only by that note. Turn off the switch to keep them. Pasted images are saved in the adjacent `assets` folder. LeafNote keeps images referenced by other notes in the notebook or by open documents. It cannot detect links in closed files outside the notebook. Back up shared images first.

### Back up or move your notes

1. Open **Settings → Storage & migration** to locate **Current notebook** and **App data and settings**. Save your work and close all windows, including sticky notes.
2. Back up `Notes/` in the initial data folder and `leafnote.db` in the active settings folder. If the portable copy uses its default data folder, you can copy the whole folder. **Back up external notebooks and images separately.**
3. When moving between computers, use the build for the destination platform. Restore the files with LeafNote closed. Reopen any external notebooks and check your notes and images before removing the originals. You can rebuild the index in **Settings → Storage & migration**.

Type or paste a folder path, or use the folder picker on the right. The setup completion page lets you copy each path or open the folder.

The first time you close the main window, choose whether to quit or keep notes and sticky windows open in the background. Change this under **Settings → General**. Click the Windows tray icon to restore the window. Right-click it on Windows, or click or right-click the menu bar icon on Mac. The menu lets you open LeafNote, create a sticky note, open settings or quit. Use the arrow keys to move, Enter to select and Esc to dismiss.

To remove an installed copy, use **Settings → About → Uninstall wizard** or open `Uninstall.exe` on Windows or `Uninstall.app` on Mac in the installation folder. Removing program files also removes system integration. Clear the program checkbox to clean individual items. Settings, search indexes and logs are optional. Notes and attachments are always preserved.

## Source and license

[Development](../scripts/dev.ps1) · [Build packages](../scripts/package/all.ps1) · [Verify packages](../scripts/package/verify-release.ps1) · [Measurements](performance.md) · [Maintenance](../AGENTS.md)

LeafNote uses Rust and GPUI for the app, sticky notes, gallery and setup wizard. No WebView or separate database is required. Browse the [source code](../src/) or the [source map](../sourcemap/INDEX.md) (in Chinese).

LeafNote is licensed under [GNU GPL version 3](../LICENSE) (`GPL-3.0-only`). The editor, sticky notes and installer default to LXGW WenKai. Use **Settings → General → Interface font** to select Mochi Mono. Both complete Regular faces are available offline. Open **Settings → About** to read or export the offline notices for the project, icons and dependencies.
