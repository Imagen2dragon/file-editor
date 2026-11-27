pub const WELCOME_README: &str = r#"# GHMD — GitHub-Style Markdown Desktop App

A fast, 100% native Rust desktop viewer and editor for `.md` files, styled after GitHub's `README.md` experience.

> [!NOTE]
> Drag and drop one or **multiple** `.md` files onto this window, press `Ctrl+O` to open multiple files in tabs, or press `Ctrl+Shift+N` to open a new browser-style window.

---

## Features

- **LaTeX Math Rendering**: Inline math like $E = mc^2$ and $\alpha + \beta = \gamma$, plus display equations (`$$...$$` and ```` ```math ````) with fractions, roots, integrals, summations, and matrices.
- **Repository / Folder Explorer**: Open a folder (`Ctrl+Shift+O`) or drop a folder onto the window to browse all `.md` files like a GitHub repository.
- **Export to GitHub HTML**: Export any document to a standalone styled `.html` file (`Ctrl+E`).
- **Auto-Reload & Find/Replace**: Automatically reloads files modified on disk, plus Find (`Ctrl+F`) & Replace (`Ctrl+H`) in the editor.
- **Browser-Style Tabs & Multiple Windows**: Open multiple `.md` files as tabs (`Ctrl+T` new tab, `Ctrl+W` close tab, `Ctrl+Tab` switch tabs), right-click a tab to **Move to New Window**, or launch new independent windows (`Ctrl+Shift+N`).
- **Multi-File Support**: Select multiple files in `Open Files...`, drag & drop multiple `.md` files onto any window, or pass multiple paths on the command line.
- **GitHub Flavored Markdown (GFM)**: Headings with dividers, tables, task lists, strikethrough, footnotes, and fenced code blocks.
- **GitHub Alerts**: Supports `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, and `[!CAUTION]` callouts.
- **Syntax Highlighting**: Built-in highlighting for Rust, Python, JavaScript, JSON, Bash, TOML, YAML, and more with one-click **Copy**.
- **Interactive Checkboxes**: Click task list items directly in **Reader** or **Split** mode to toggle them in the Markdown source.
- **Reader / Split / Write Modes**: Switch seamlessly between distraction-free reading and live side-by-side editing.
- **GitHub Light & Dark Themes**: Toggle anytime from the top toolbar.

> [!TIP]
> Use `Ctrl+F` to search inside the document, or toggle the **Outline** sidebar to jump straight to any heading.

---

## Quick Demo

### Interactive Task List

- [x] Build 100% native Rust GUI with `eframe` / `egui`
- [x] Implement GitHub Light & Dark color palettes
- [x] Support GFM tables, alerts, and syntax-highlighted code blocks
- [ ] Open your own `README.md` file (`Ctrl+O`)

### Syntax-Highlighted Code

```rust
use std::path::PathBuf;

fn main() {
    let readme = PathBuf::from("README.md");
    println!("Viewing {} with native Rust!", readme.display());
}
```

### LaTeX Math Showcase

Inline math fits naturally inside prose: Euler's identity $e^{i\pi} + 1 = 0$, the quadratic formula $x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$, and sets $x \in \mathbb{R}^n$.

$$
\sum_{k=1}^{n} k^2 = \frac{n(n+1)(2n+1)}{6}, \qquad \int_{0}^{\infty} e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

```math
A = \begin{pmatrix} \cos\theta & -\sin\theta \\ \sin\theta & \cos\theta \end{pmatrix}
```

### GitHub-Style Tables

| Shortcut | Action | Mode |
| :--- | :---: | ---: |
| `Ctrl + O` / `Ctrl + Shift + O` | Open `.md` files / Open folder | All |
| `Ctrl + T` / `Ctrl + W` | New tab / Close tab | All |
| `Ctrl + Shift + N` | Open a new window | All |
| `Ctrl + E` | Export to GitHub HTML | All |
| `Ctrl + F` / `Ctrl + H` | Find / Find & Replace | All |
| `Ctrl + 1 / 2 / 3` | Reader / Split / Write | All |
| `Ctrl + = / - / 0` | Zoom in / out / reset | All |

### Callout Showcase

> [!IMPORTANT]
> Local relative links like `[Guide](./GUIDE.md)` open directly in GHMD, while web links open in your default browser.

> [!WARNING]
> Unsaved changes are indicated with `*` in the window title and top bar.

<details>
<summary>Click to expand collapsible details (&lt;details&gt; tag)</summary>

GHMD even supports GitHub's `<details>` and `<summary>` blocks natively!

- Nested **bold**, *italic*, ~~strikethrough~~, and `inline_code()` all work inside collapsible sections.

</details>
"#;
