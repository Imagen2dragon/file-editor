# GHMD — Native Rust GitHub-Style Markdown Desktop App

**GHMD** is a 100% native Rust desktop application (`eframe` / `egui`) for viewing and editing `.md` files with GitHub `README.md` styling — no WebView or browser runtime required.

> [!NOTE]
> Built with `eframe`, `pulldown-cmark`, `syntect`, `rfd`, `image`, and `arboard`.

## Features

- **GitHub Flavored Markdown (GFM)**:
  - Headings (`H1`–`H6`) with `H1`/`H2` bottom dividers and clickable Table of Contents outline
  - Bordered, striped tables with column alignments
  - Interactive task lists (`- [ ]` / `- [x]`) — click checkboxes directly in Reader or Split mode to update the source
  - Fenced code blocks with syntax highlighting (`syntect`) and one-click **Copy**
  - GitHub Alerts (`[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]`)
  - Collapsible `<details><summary>...</summary></details>` blocks
  - Local relative image rendering and clickable links (relative `.md` links open directly inside GHMD)
- **Native LaTeX Math Rendering**:
  - Inline math (`$E = mc^2$`, `$\alpha + \beta$`) and display math (`$$...$$` and ```` ```math ```` blocks)
  - Baseline-aligned fractions (`\frac`), roots (`\sqrt`), subscripts/superscripts, big operators (`\sum`, `\int`, `\prod`, `\lim`), matrices (`pmatrix`, `bmatrix`, `cases`), accents (`\hat`, `\vec`, `\bar`), Greek letters, and one-click **Copy LaTeX**
- **Repository / Folder Explorer**:
  - Open any folder (`Ctrl+Shift+O`) or drop a folder onto the window to browse all `.md` files in the **Files** sidebar tab
- **Export, Auto-Reload & Find/Replace**:
  - Export any document to a standalone GitHub-styled `.html` file (`Ctrl+E`)
  - Auto-reload files cleanly when modified on disk (`🔄 Auto` toggle)
  - Find (`Ctrl+F`) & Replace (`Ctrl+H`) in Split and Write modes
  - Persistent Light/Dark theme preference
- **Three View Modes**:
  - **Reader** (`Ctrl+1`): Centered GitHub `README.md` card layout
  - **Split** (`Ctrl+2`): Resizable side-by-side Markdown editor and live GitHub preview
  - **Write** (`Ctrl+3`): Focused Markdown editor with quick snippet toolbar
- **GitHub Light & Dark Themes**: Toggle anytime from the toolbar
- **Browser-Style Tabs & Multiple Windows**:
  - Open multiple `.md` files in tabs (`Ctrl+T` new tab, `Ctrl+W` or middle-click to close, `Ctrl+Shift+T` to reopen closed tab, `Ctrl+Tab` to cycle tabs)
  - Right-click any tab to **Move to New Window**, **Duplicate Tab**, or **Close Other Tabs**
  - Open multiple independent windows via **New Window** (`Ctrl+Shift+N`) or **Open in New Window...**
  - Visual drag-and-drop overlay when dropping files or folders and `F1` / `?` keyboard shortcuts dialog
- **Multi-File Opening**:
  - Pick multiple `.md` files at once via **Open Files...** (`Ctrl+O`)
  - Drag & drop multiple `.md` files onto any window or onto the Desktop shortcut
  - Pass multiple files on the CLI: `ghmd README.md CHANGELOG.md docs/GUIDE.md`
- **Desktop Convenience**:
  - Recent files list, Find in document (`Ctrl+F`), Zoom (`Ctrl+=`/`Ctrl+-`/`Ctrl+0`), and unsaved-changes prompt

## Build & Run

```bash
# Run in development mode
cargo run

# Open multiple Markdown files directly
cargo run -- README.md CHANGELOG.md

# Build optimized standalone executable
cargo build --release
```

The compiled executable will be at `target/release/ghmd.exe`.
