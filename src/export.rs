use pulldown_cmark::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd, html};

pub fn render_github_html(title: &str, markdown: &str, dark: bool) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_MATH);

    let mut events = Vec::new();
    let mut in_math_code = false;
    let mut math_buf = String::new();

    for ev in Parser::new_ext(markdown, options) {
        match ev {
            Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(ref info)))
                if info.trim().eq_ignore_ascii_case("math") =>
            {
                in_math_code = true;
                math_buf.clear();
            }
            Event::Text(ref t) if in_math_code => {
                math_buf.push_str(t);
            }
            Event::End(TagEnd::CodeBlock) if in_math_code => {
                in_math_code = false;
                let escaped = escape_html(math_buf.trim());
                events.push(Event::Html(
                    format!("<div class=\"math-display\">$${escaped}$$</div>\n").into(),
                ));
            }
            Event::InlineMath(m) => {
                let escaped = escape_html(&m);
                events.push(Event::Html(format!("\\({escaped}\\)").into()));
            }
            Event::DisplayMath(m) => {
                let escaped = escape_html(&m);
                events.push(Event::Html(
                    format!("<div class=\"math-display\">$${escaped}$$</div>\n").into(),
                ));
            }
            other => events.push(other),
        }
    }

    let mut body_html = String::new();
    html::push_html(&mut body_html, events.into_iter());

    let (bg, card_bg, fg, muted, border, subtle, link) = if dark {
        (
            "#010409", "#0d1117", "#e6edf3", "#8b949e", "#30363d", "#161b22", "#4493f8",
        )
    } else {
        (
            "#f6f8fa", "#ffffff", "#1f2328", "#636c76", "#d0d7de", "#f6f8fa", "#0969da",
        )
    };

    let safe_title = escape_html(title);
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>{safe_title}</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.css" />
  <script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/katex.min.js"></script>
  <script defer src="https://cdn.jsdelivr.net/npm/katex@0.16.11/dist/contrib/auto-render.min.js"
    onload="renderMathInElement(document.body, {{delimiters: [{{left: '$$', right: '$$', display: true}}, {{left: '\\(', right: '\\)', display: false}}]}});"></script>
  <style>
    body {{
      margin: 0;
      padding: 32px 16px;
      background: {bg};
      color: {fg};
      font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "Noto Sans", Helvetica, Arial, sans-serif;
      line-height: 1.6;
    }}
    .markdown-body {{
      max-width: 900px;
      margin: 0 auto;
      background: {card_bg};
      border: 1px solid {border};
      border-radius: 6px;
      padding: 32px 40px;
      box-sizing: border-box;
    }}
    h1, h2 {{ border-bottom: 1px solid {border}; padding-bottom: .3em; }}
    a {{ color: {link}; text-decoration: none; }}
    a:hover {{ text-decoration: underline; }}
    code {{
      background: {subtle};
      padding: 0.2em 0.4em;
      border-radius: 6px;
      font-family: ui-monospace, SFMono-Regular, Consolas, monospace;
      font-size: 85%;
    }}
    pre {{
      background: {subtle};
      border: 1px solid {border};
      border-radius: 6px;
      padding: 16px;
      overflow-x: auto;
    }}
    pre code {{ background: transparent; padding: 0; }}
    blockquote {{
      margin: 0 0 16px 0;
      padding: 0 1em;
      color: {muted};
      border-left: 0.25em solid {border};
    }}
    table {{ border-collapse: collapse; width: 100%; margin-bottom: 16px; }}
    th, td {{ border: 1px solid {border}; padding: 6px 13px; }}
    th, tr:nth-child(2n) {{ background: {subtle}; }}
    hr {{ height: 0.25em; padding: 0; margin: 24px 0; background-color: {border}; border: 0; }}
    .math-display {{ overflow-x: auto; text-align: center; margin: 16px 0; }}
    img {{ max-width: 100%; }}
  </style>
</head>
<body>
  <article class="markdown-body">
{body_html}
  </article>
</body>
</html>
"#
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_github_html_with_math_and_table() {
        let html = render_github_html(
            "Test",
            "# Hello\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n\n$$x^2 + y^2$$\n",
            false,
        );
        assert!(html.contains("<title>Test</title>"));
        assert!(html.contains("<table>"));
        assert!(html.contains("$$x^2 + y^2$$"));
    }
}
