use egui::text::{Fonts, LayoutJob, TextFormat};
use egui::{Color32, FontFamily, FontId, Pos2, Rect, Shape, Stroke, StrokeKind, pos2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccentKind {
    Hat,
    Bar,
    Vec,
    Tilde,
    Dot,
    Ddot,
    Overline,
    Underline,
    Boxed,
}

#[derive(Debug, Clone)]
pub enum MathNode {
    Row(Vec<MathNode>),
    Text {
        text: String,
        italic: bool,
        bold: bool,
        mono: bool,
    },
    Operator(String),
    Frac {
        num: Box<MathNode>,
        den: Box<MathNode>,
    },
    Sqrt {
        index: Option<Box<MathNode>>,
        body: Box<MathNode>,
    },
    Script {
        base: Box<MathNode>,
        sup: Option<Box<MathNode>>,
        sub: Option<Box<MathNode>>,
    },
    BigOp {
        symbol: String,
        is_word: bool,
        sup: Option<Box<MathNode>>,
        sub: Option<Box<MathNode>>,
    },
    Accent {
        kind: AccentKind,
        body: Box<MathNode>,
    },
    Delimited {
        left: String,
        right: String,
        body: Box<MathNode>,
    },
    Matrix {
        left: String,
        right: String,
        rows: Vec<Vec<MathNode>>,
    },
    Space(f32),
}

pub fn parse_latex(input: &str) -> MathNode {
    let tokens = tokenize(input);
    let mut parser = MathParser {
        tokens: &tokens,
        pos: 0,
    };
    parser.parse_row(&[])
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Caret,
    Underscore,
    Amp,
    DoubleBackslash,
    Command(String),
    TextRun(String),
    Space,
}

fn tokenize(input: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        match ch {
            '{' => {
                out.push(Tok::LBrace);
                i += 1;
            }
            '}' => {
                out.push(Tok::RBrace);
                i += 1;
            }
            '[' => {
                out.push(Tok::LBracket);
                i += 1;
            }
            ']' => {
                out.push(Tok::RBracket);
                i += 1;
            }
            '^' => {
                out.push(Tok::Caret);
                i += 1;
            }
            '_' => {
                out.push(Tok::Underscore);
                i += 1;
            }
            '&' => {
                out.push(Tok::Amp);
                i += 1;
            }
            '\\' => {
                i += 1;
                if i >= chars.len() {
                    break;
                }
                if chars[i] == '\\' {
                    out.push(Tok::DoubleBackslash);
                    i += 1;
                } else if chars[i].is_ascii_alphabetic() {
                    let start = i;
                    while i < chars.len() && chars[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let cmd: String = chars[start..i].iter().collect();
                    out.push(Tok::Command(cmd));
                } else {
                    let sym = chars[i].to_string();
                    out.push(Tok::Command(sym));
                    i += 1;
                }
            }
            c if c.is_whitespace() => {
                while i < chars.len() && chars[i].is_whitespace() {
                    i += 1;
                }
                out.push(Tok::Space);
            }
            c => {
                out.push(Tok::TextRun(c.to_string()));
                i += 1;
            }
        }
    }

    out
}

struct MathParser<'a> {
    tokens: &'a [Tok],
    pos: usize,
}

impl<'a> MathParser<'a> {
    fn peek(&self) -> Option<&'a Tok> {
        self.tokens.get(self.pos)
    }

    fn next(&mut self) -> Option<&'a Tok> {
        let t = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(t)
    }

    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(Tok::Space)) {
            self.pos += 1;
        }
    }

    fn parse_row(&mut self, stop_cmds: &[&str]) -> MathNode {
        let mut nodes = Vec::new();

        while let Some(tok) = self.peek() {
            match tok {
                Tok::RBrace | Tok::Amp | Tok::DoubleBackslash => break,
                Tok::Command(c) if stop_cmds.contains(&c.as_str()) => break,
                Tok::Space => {
                    self.next();
                }
                _ => {
                    if let Some(node) = self.parse_atom_with_scripts() {
                        nodes.push(node);
                    }
                }
            }
        }

        if nodes.len() == 1 {
            nodes.remove(0)
        } else {
            MathNode::Row(nodes)
        }
    }

    fn parse_group_or_atom(&mut self) -> MathNode {
        self.skip_spaces();
        match self.peek() {
            Some(Tok::LBrace) => {
                self.next();
                let inner = self.parse_row(&[]);
                if matches!(self.peek(), Some(Tok::RBrace)) {
                    self.next();
                }
                inner
            }
            _ => self.parse_single_atom().unwrap_or(MathNode::Row(Vec::new())),
        }
    }

    fn parse_atom_with_scripts(&mut self) -> Option<MathNode> {
        let mut base = self.parse_single_atom()?;
        let mut sup: Option<Box<MathNode>> = None;
        let mut sub: Option<Box<MathNode>> = None;

        loop {
            self.skip_spaces();
            match self.peek() {
                Some(Tok::Caret) if sup.is_none() => {
                    self.next();
                    sup = Some(Box::new(self.parse_group_or_atom()));
                }
                Some(Tok::Underscore) if sub.is_none() => {
                    self.next();
                    sub = Some(Box::new(self.parse_group_or_atom()));
                }
                _ => break,
            }
        }

        if sup.is_some() || sub.is_some() {
            if let MathNode::BigOp {
                symbol,
                is_word,
                sup: None,
                sub: None,
            } = base
            {
                base = MathNode::BigOp {
                    symbol,
                    is_word,
                    sup,
                    sub,
                };
            } else {
                base = MathNode::Script {
                    base: Box::new(base),
                    sup,
                    sub,
                };
            }
        }

        Some(base)
    }

    fn parse_single_atom(&mut self) -> Option<MathNode> {
        self.skip_spaces();
        let tok = self.next()?.clone();

        match tok {
            Tok::LBrace => {
                let inner = self.parse_row(&[]);
                if matches!(self.peek(), Some(Tok::RBrace)) {
                    self.next();
                }
                Some(inner)
            }
            Tok::RBrace | Tok::Amp | Tok::DoubleBackslash | Tok::Space => None,
            Tok::LBracket => Some(MathNode::Text {
                text: "[".to_string(),
                italic: false,
                bold: false,
                mono: false,
            }),
            Tok::RBracket => Some(MathNode::Text {
                text: "]".to_string(),
                italic: false,
                bold: false,
                mono: false,
            }),
            Tok::Caret | Tok::Underscore => None,
            Tok::TextRun(ch) => Some(classify_char(&ch)),
            Tok::Command(cmd) => Some(self.parse_command(&cmd)),
        }
    }

    fn parse_command(&mut self, cmd: &str) -> MathNode {
        match cmd {
            "frac" | "dfrac" | "tfrac" => {
                let num = self.parse_group_or_atom();
                let den = self.parse_group_or_atom();
                MathNode::Frac {
                    num: Box::new(num),
                    den: Box::new(den),
                }
            }
            "binom" | "dbinom" | "tbinom" => {
                let num = self.parse_group_or_atom();
                let den = self.parse_group_or_atom();
                let stacked = MathNode::Matrix {
                    left: "(".to_string(),
                    right: ")".to_string(),
                    rows: vec![vec![num], vec![den]],
                };
                stacked
            }
            "sqrt" => {
                self.skip_spaces();
                let index = if matches!(self.peek(), Some(Tok::LBracket)) {
                    self.next();
                    let mut idx_tokens = Vec::new();
                    let mut depth = 0usize;
                    while let Some(t) = self.peek() {
                        match t {
                            Tok::LBrace => depth += 1,
                            Tok::RBrace => depth = depth.saturating_sub(1),
                            Tok::RBracket if depth == 0 => {
                                self.next();
                                break;
                            }
                            _ => {}
                        }
                        idx_tokens.push(self.next().unwrap().clone());
                    }
                    let mut sub_p = MathParser {
                        tokens: &idx_tokens,
                        pos: 0,
                    };
                    Some(Box::new(sub_p.parse_row(&[])))
                } else {
                    None
                };
                let body = self.parse_group_or_atom();
                MathNode::Sqrt {
                    index,
                    body: Box::new(body),
                }
            }
            "left" => {
                let left = self.parse_delimiter();
                let body = self.parse_row(&["right"]);
                let right = if matches!(self.peek(), Some(Tok::Command(c)) if c == "right") {
                    self.next();
                    self.parse_delimiter()
                } else {
                    "".to_string()
                };
                MathNode::Delimited {
                    left,
                    right,
                    body: Box::new(body),
                }
            }
            "right" => MathNode::Row(Vec::new()),
            "begin" => {
                let env = self.parse_plain_braced();
                self.parse_environment(&env)
            }
            "end" => {
                let _ = self.parse_plain_braced();
                MathNode::Row(Vec::new())
            }
            "hat" | "widehat" => MathNode::Accent {
                kind: AccentKind::Hat,
                body: Box::new(self.parse_group_or_atom()),
            },
            "bar" => MathNode::Accent {
                kind: AccentKind::Bar,
                body: Box::new(self.parse_group_or_atom()),
            },
            "vec" | "overrightarrow" => MathNode::Accent {
                kind: AccentKind::Vec,
                body: Box::new(self.parse_group_or_atom()),
            },
            "tilde" | "widetilde" => MathNode::Accent {
                kind: AccentKind::Tilde,
                body: Box::new(self.parse_group_or_atom()),
            },
            "dot" => MathNode::Accent {
                kind: AccentKind::Dot,
                body: Box::new(self.parse_group_or_atom()),
            },
            "ddot" => MathNode::Accent {
                kind: AccentKind::Ddot,
                body: Box::new(self.parse_group_or_atom()),
            },
            "overline" => MathNode::Accent {
                kind: AccentKind::Overline,
                body: Box::new(self.parse_group_or_atom()),
            },
            "underline" => MathNode::Accent {
                kind: AccentKind::Underline,
                body: Box::new(self.parse_group_or_atom()),
            },
            "boxed" => MathNode::Accent {
                kind: AccentKind::Boxed,
                body: Box::new(self.parse_group_or_atom()),
            },
            "text" | "textrm" | "mathrm" | "operatorname" => {
                let txt = self.parse_plain_braced();
                MathNode::Text {
                    text: txt,
                    italic: false,
                    bold: false,
                    mono: false,
                }
            }
            "mathbf" | "textbf" | "boldsymbol" | "bm" => {
                let mut inner = self.parse_group_or_atom();
                set_bold(&mut inner);
                inner
            }
            "mathit" | "textit" => MathNode::Text {
                text: self.parse_plain_braced(),
                italic: true,
                bold: false,
                mono: false,
            },
            "mathtt" | "texttt" => MathNode::Text {
                text: self.parse_plain_braced(),
                italic: false,
                bold: false,
                mono: true,
            },
            "mathbb" => {
                let txt = self.parse_plain_braced();
                MathNode::Text {
                    text: to_blackboard_bold(&txt),
                    italic: false,
                    bold: false,
                    mono: false,
                }
            }
            "mathcal" | "mathscr" => MathNode::Text {
                text: self.parse_plain_braced(),
                italic: true,
                bold: false,
                mono: false,
            },
            "," => MathNode::Space(3.0),
            ":" => MathNode::Space(4.5),
            ";" => MathNode::Space(6.0),
            " " => MathNode::Space(5.0),
            "!" => MathNode::Space(-2.0),
            "quad" => MathNode::Space(14.0),
            "qquad" => MathNode::Space(26.0),
            "limits" | "nolimits" | "displaystyle" | "textstyle" => MathNode::Row(Vec::new()),
            _ => {
                if let Some((sym, is_word)) = lookup_big_op(cmd) {
                    return MathNode::BigOp {
                        symbol: sym.to_string(),
                        is_word,
                        sup: None,
                        sub: None,
                    };
                }
                if let Some(func) = lookup_upright_func(cmd) {
                    return MathNode::Text {
                        text: func.to_string(),
                        italic: false,
                        bold: false,
                        mono: false,
                    };
                }
                if let Some(op) = lookup_operator(cmd) {
                    return MathNode::Operator(op.to_string());
                }
                if let Some(sym) = lookup_symbol(cmd) {
                    return MathNode::Text {
                        text: sym.to_string(),
                        italic: cmd.chars().all(|c| c.is_ascii_lowercase()) && is_greek_lower(cmd),
                        bold: false,
                        mono: false,
                    };
                }
                // Fallback: render unknown command literally
                MathNode::Text {
                    text: format!("\\{cmd}"),
                    italic: false,
                    bold: false,
                    mono: true,
                }
            }
        }
    }

    fn parse_delimiter(&mut self) -> String {
        self.skip_spaces();
        match self.next() {
            Some(Tok::TextRun(s)) => {
                if s == "." {
                    String::new()
                } else {
                    s.clone()
                }
            }
            Some(Tok::LBracket) => "[".to_string(),
            Some(Tok::RBracket) => "]".to_string(),
            Some(Tok::Command(c)) => match c.as_str() {
                "{" => "{".to_string(),
                "}" => "}".to_string(),
                "|" => "‖".to_string(),
                "langle" => "⟨".to_string(),
                "rangle" => "⟩".to_string(),
                "lfloor" => "⌊".to_string(),
                "rfloor" => "⌋".to_string(),
                "lceil" => "⌈".to_string(),
                "rceil" => "⌉".to_string(),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }

    fn parse_plain_braced(&mut self) -> String {
        self.skip_spaces();
        if !matches!(self.peek(), Some(Tok::LBrace)) {
            return match self.next() {
                Some(Tok::TextRun(s)) => s.clone(),
                Some(Tok::Command(c)) => lookup_symbol(c).unwrap_or(c).to_string(),
                _ => String::new(),
            };
        }
        self.next();
        let mut out = String::new();
        let mut depth = 1usize;
        while let Some(t) = self.next() {
            match t {
                Tok::LBrace => {
                    depth += 1;
                    out.push('{');
                }
                Tok::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    out.push('}');
                }
                Tok::Space => out.push(' '),
                Tok::TextRun(s) => out.push_str(s),
                Tok::LBracket => out.push('['),
                Tok::RBracket => out.push(']'),
                Tok::Caret => out.push('^'),
                Tok::Underscore => out.push('_'),
                Tok::Amp => out.push('&'),
                Tok::DoubleBackslash => out.push('\n'),
                Tok::Command(c) => {
                    if let Some(s) = lookup_symbol(c).or_else(|| lookup_operator(c)) {
                        out.push_str(s);
                    } else {
                        out.push_str(c);
                    }
                }
            }
        }
        out
    }

    fn parse_environment(&mut self, env: &str) -> MathNode {
        let (left, right) = match env {
            "pmatrix" => ("(".to_string(), ")".to_string()),
            "bmatrix" => ("[".to_string(), "]".to_string()),
            "Bmatrix" => ("{".to_string(), "}".to_string()),
            "vmatrix" => ("|".to_string(), "|".to_string()),
            "Vmatrix" => ("‖".to_string(), "‖".to_string()),
            "cases" => ("{".to_string(), String::new()),
            _ => (String::new(), String::new()),
        };

        // Optional column spec for array: \begin{array}{cc}
        if env == "array" {
            self.skip_spaces();
            if matches!(self.peek(), Some(Tok::LBrace)) {
                let _ = self.parse_plain_braced();
            }
        }

        let mut rows: Vec<Vec<MathNode>> = Vec::new();
        let mut current_row: Vec<MathNode> = Vec::new();

        loop {
            let cell = self.parse_row(&["end"]);
            current_row.push(cell);

            match self.peek() {
                Some(Tok::Amp) => {
                    self.next();
                }
                Some(Tok::DoubleBackslash) => {
                    self.next();
                    rows.push(std::mem::take(&mut current_row));
                }
                Some(Tok::Command(c)) if c == "end" => {
                    self.next();
                    let _ = self.parse_plain_braced();
                    if !current_row.is_empty() {
                        rows.push(current_row);
                    }
                    break;
                }
                None => {
                    if !current_row.is_empty() {
                        rows.push(current_row);
                    }
                    break;
                }
                _ => {
                    self.next();
                }
            }
        }

        MathNode::Matrix { left, right, rows }
    }
}

fn classify_char(ch: &str) -> MathNode {
    match ch {
        "+" | "-" | "=" | "<" | ">" => MathNode::Operator(if ch == "-" { "−".into() } else { ch.into() }),
        "*" => MathNode::Operator("∗".into()),
        "," | ";" | ":" => MathNode::Text {
            text: format!("{ch} "),
            italic: false,
            bold: false,
            mono: false,
        },
        c if c.chars().all(|x| x.is_ascii_alphabetic()) => MathNode::Text {
            text: c.to_string(),
            italic: true,
            bold: false,
            mono: false,
        },
        _ => MathNode::Text {
            text: ch.to_string(),
            italic: false,
            bold: false,
            mono: false,
        },
    }
}

fn set_bold(node: &mut MathNode) {
    match node {
        MathNode::Text { bold, .. } => *bold = true,
        MathNode::Row(items) => {
            for item in items {
                set_bold(item);
            }
        }
        _ => {}
    }
}

fn to_blackboard_bold(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'A' => '𝔸',
            'B' => '𝔹',
            'C' => 'ℂ',
            'D' => '𝔻',
            'E' => '𝔼',
            'F' => '𝔽',
            'G' => '𝔾',
            'H' => 'ℍ',
            'I' => '𝕀',
            'J' => '𝕁',
            'K' => '𝕂',
            'L' => '𝕃',
            'M' => '𝕄',
            'N' => 'ℕ',
            'O' => '𝕆',
            'P' => 'ℙ',
            'Q' => 'ℚ',
            'R' => 'ℝ',
            'S' => '𝕊',
            'T' => '𝕋',
            'U' => '𝕌',
            'V' => '𝕍',
            'W' => '𝕎',
            'X' => '𝕏',
            'Y' => '𝕐',
            'Z' => 'ℤ',
            _ => c,
        })
        .collect()
}

fn is_greek_lower(cmd: &str) -> bool {
    matches!(
        cmd,
        "alpha"
            | "beta"
            | "gamma"
            | "delta"
            | "epsilon"
            | "varepsilon"
            | "zeta"
            | "eta"
            | "theta"
            | "vartheta"
            | "iota"
            | "kappa"
            | "lambda"
            | "mu"
            | "nu"
            | "xi"
            | "pi"
            | "varpi"
            | "rho"
            | "varrho"
            | "sigma"
            | "varsigma"
            | "tau"
            | "upsilon"
            | "phi"
            | "varphi"
            | "chi"
            | "psi"
            | "omega"
    )
}

fn lookup_big_op(cmd: &str) -> Option<(&'static str, bool)> {
    Some(match cmd {
        "sum" => ("∑", false),
        "prod" => ("∏", false),
        "coprod" => ("∐", false),
        "int" => ("∫", false),
        "iint" => ("∬", false),
        "iiint" => ("∭", false),
        "oint" => ("∮", false),
        "bigcup" => ("⋃", false),
        "bigcap" => ("⋂", false),
        "bigoplus" => ("⨁", false),
        "bigotimes" => ("⨂", false),
        "bigvee" => ("⋁", false),
        "bigwedge" => ("⋀", false),
        "lim" => ("lim", true),
        "limsup" => ("lim sup", true),
        "liminf" => ("lim inf", true),
        "sup" => ("sup", true),
        "inf" => ("inf", true),
        "max" => ("max", true),
        "min" => ("min", true),
        "argmax" => ("arg max", true),
        "argmin" => ("arg min", true),
        _ => return None,
    })
}

fn lookup_upright_func(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "sin" => "sin",
        "cos" => "cos",
        "tan" => "tan",
        "cot" => "cot",
        "sec" => "sec",
        "csc" => "csc",
        "arcsin" => "arcsin",
        "arccos" => "arccos",
        "arctan" => "arctan",
        "sinh" => "sinh",
        "cosh" => "cosh",
        "tanh" => "tanh",
        "log" => "log",
        "ln" => "ln",
        "lg" => "lg",
        "exp" => "exp",
        "det" => "det",
        "dim" => "dim",
        "ker" => "ker",
        "gcd" => "gcd",
        "lcm" => "lcm",
        "deg" => "deg",
        "arg" => "arg",
        "Pr" => "Pr",
        "mod" | "bmod" => "mod",
        "pmod" => "mod",
        _ => return None,
    })
}

fn lookup_operator(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        "pm" => "±",
        "mp" => "∓",
        "times" => "×",
        "div" => "÷",
        "cdot" => "·",
        "ast" => "∗",
        "star" => "⋆",
        "circ" => "∘",
        "bullet" => "•",
        "oplus" => "⊕",
        "ominus" => "⊖",
        "otimes" => "⊗",
        "oslash" => "⊘",
        "odot" => "⊙",
        "leq" | "le" => "≤",
        "geq" | "ge" => "≥",
        "neq" | "ne" => "≠",
        "approx" => "≈",
        "equiv" => "≡",
        "sim" => "∼",
        "simeq" => "≃",
        "cong" => "≅",
        "propto" => "∝",
        "ll" => "≪",
        "gg" => "≫",
        "prec" => "≺",
        "succ" => "≻",
        "subset" => "⊂",
        "subseteq" => "⊆",
        "supset" => "⊃",
        "supseteq" => "⊇",
        "in" => "∈",
        "notin" => "∉",
        "ni" => "∋",
        "cup" => "∪",
        "cap" => "∩",
        "setminus" => "∖",
        "land" | "wedge" => "∧",
        "lor" | "vee" => "∨",
        "to" | "rightarrow" => "→",
        "leftarrow" | "gets" => "←",
        "leftrightarrow" => "↔",
        "Rightarrow" | "implies" => "⇒",
        "Leftarrow" => "⇐",
        "Leftrightarrow" | "iff" => "⇔",
        "mapsto" => "↦",
        "uparrow" => "↑",
        "downarrow" => "↓",
        "Uparrow" => "⇑",
        "Downarrow" => "⇓",
        "mid" => "|",
        "parallel" => "∥",
        "perp" => "⊥",
        "models" => "⊨",
        "vdash" => "⊢",
        _ => return None,
    })
}

fn lookup_symbol(cmd: &str) -> Option<&'static str> {
    Some(match cmd {
        // Greek lowercase
        "alpha" => "α",
        "beta" => "β",
        "gamma" => "γ",
        "delta" => "δ",
        "epsilon" => "ϵ",
        "varepsilon" => "ε",
        "zeta" => "ζ",
        "eta" => "η",
        "theta" => "θ",
        "vartheta" => "ϑ",
        "iota" => "ι",
        "kappa" => "κ",
        "lambda" => "λ",
        "mu" => "μ",
        "nu" => "ν",
        "xi" => "ξ",
        "pi" => "π",
        "varpi" => "ϖ",
        "rho" => "ρ",
        "varrho" => "ϱ",
        "sigma" => "σ",
        "varsigma" => "ς",
        "tau" => "τ",
        "upsilon" => "υ",
        "phi" => "ϕ",
        "varphi" => "φ",
        "chi" => "χ",
        "psi" => "ψ",
        "omega" => "ω",
        // Greek uppercase
        "Gamma" => "Γ",
        "Delta" => "Δ",
        "Theta" => "Θ",
        "Lambda" => "Λ",
        "Xi" => "Ξ",
        "Pi" => "Π",
        "Sigma" => "Σ",
        "Upsilon" => "Υ",
        "Phi" => "Φ",
        "Psi" => "Ψ",
        "Omega" => "Ω",
        // Common symbols
        "infty" => "∞",
        "partial" => "∂",
        "nabla" => "∇",
        "forall" => "∀",
        "exists" => "∃",
        "nexists" => "∄",
        "neg" | "lnot" => "¬",
        "emptyset" => "∅",
        "varnothing" => "∅",
        "hbar" => "ℏ",
        "ell" => "ℓ",
        "Re" => "ℜ",
        "Im" => "ℑ",
        "aleph" => "ℵ",
        "wp" => "℘",
        "prime" => "′",
        "angle" => "∠",
        "triangle" => "△",
        "square" => "□",
        "dots" | "ldots" => "…",
        "cdots" => "⋯",
        "vdots" => "⋮",
        "ddots" => "⋱",
        "langle" => "⟨",
        "rangle" => "⟩",
        "lfloor" => "⌊",
        "rfloor" => "⌋",
        "lceil" => "⌈",
        "rceil" => "⌉",
        "{" => "{",
        "}" => "}",
        "%" => "%",
        "$" => "$",
        "&" => "&",
        "#" => "#",
        "_" => "_",
        "|" => "‖",
        _ => return None,
    })
}

/// Box layout metrics for baseline-aligned math rendering
#[derive(Debug, Clone)]
pub struct BoxMetrics {
    pub width: f32,
    pub ascent: f32,
    pub descent: f32,
}

impl BoxMetrics {
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }
}

pub fn measure_math(node: &MathNode, fonts: &Fonts, font_size: f32, display: bool) -> BoxMetrics {
    match node {
        MathNode::Space(px) => BoxMetrics {
            width: *px * (font_size / 16.0),
            ascent: 0.0,
            descent: 0.0,
        },
        MathNode::Text {
            text,
            italic,
            bold,
            mono,
        } => {
            let family = pick_family(*bold, *mono);
            let mut job = LayoutJob::default();
            job.append(
                text,
                0.0,
                TextFormat {
                    font_id: FontId::new(font_size, family),
                    color: Color32::WHITE,
                    italics: *italic && !*bold && !*mono,
                    ..Default::default()
                },
            );
            let galley = fonts.layout_job(job);
            let h = galley.size().y.max(font_size * 1.1);
            BoxMetrics {
                width: galley.size().x,
                ascent: h * 0.72,
                descent: h * 0.28,
            }
        }
        MathNode::Operator(op) => {
            let padded = format!(" {op} ");
            let galley = fonts.layout_no_wrap(
                padded,
                FontId::new(font_size, FontFamily::Proportional),
                Color32::WHITE,
            );
            let h = galley.size().y.max(font_size * 1.1);
            BoxMetrics {
                width: galley.size().x,
                ascent: h * 0.72,
                descent: h * 0.28,
            }
        }
        MathNode::Row(items) => {
            if items.is_empty() {
                return BoxMetrics {
                    width: 0.0,
                    ascent: font_size * 0.65,
                    descent: font_size * 0.2,
                };
            }
            let mut w = 0.0;
            let mut asc = font_size * 0.65;
            let mut desc = font_size * 0.2;
            for item in items {
                let m = measure_math(item, fonts, font_size, display);
                w += m.width;
                asc = asc.max(m.ascent);
                desc = desc.max(m.descent);
            }
            BoxMetrics {
                width: w,
                ascent: asc,
                descent: desc,
            }
        }
        MathNode::Frac { num, den } => {
            let sub_sz = (font_size * 0.82).max(10.0);
            let nm = measure_math(num, fonts, sub_sz, false);
            let dm = measure_math(den, fonts, sub_sz, false);
            let axis = font_size * 0.30;
            let gap = font_size * 0.16;
            let width = nm.width.max(dm.width) + font_size * 0.45;
            let ascent = axis + gap + nm.height();
            let descent = (gap + dm.height() - axis).max(dm.height() * 0.65);
            BoxMetrics {
                width,
                ascent,
                descent,
            }
        }
        MathNode::Sqrt { index, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let idx_w = if let Some(idx) = index {
                measure_math(idx, fonts, (font_size * 0.60).max(9.0), false).width
            } else {
                0.0
            };
            let hook_w = (font_size * 0.65).max(idx_w + 4.0);
            let top_pad = font_size * 0.22;
            BoxMetrics {
                width: hook_w + bm.width + font_size * 0.25,
                ascent: bm.ascent + top_pad,
                descent: bm.descent + font_size * 0.06,
            }
        }
        MathNode::Script { base, sup, sub } => {
            let bm = measure_math(base, fonts, font_size, display);
            let scr_sz = (font_size * 0.70).max(9.5);
            let sup_m = sup
                .as_ref()
                .map(|s| measure_math(s, fonts, scr_sz, false));
            let sub_m = sub
                .as_ref()
                .map(|s| measure_math(s, fonts, scr_sz, false));

            let scr_w = sup_m
                .as_ref()
                .map_or(0.0, |m| m.width)
                .max(sub_m.as_ref().map_or(0.0, |m| m.width));
            let asc = if let Some(sm) = &sup_m {
                bm.ascent.max(bm.ascent * 0.50 + sm.height())
            } else {
                bm.ascent
            };
            let desc = if let Some(sm) = &sub_m {
                bm.descent.max(font_size * 0.20 + sm.height() * 0.72)
            } else {
                bm.descent
            };
            BoxMetrics {
                width: bm.width + scr_w + 1.5,
                ascent: asc,
                descent: desc,
            }
        }
        MathNode::BigOp {
            symbol,
            is_word,
            sup,
            sub,
        } => {
            let op_sz = if *is_word {
                font_size
            } else if display {
                font_size * 1.45
            } else {
                font_size * 1.15
            };
            let op_galley = fonts.layout_no_wrap(
                symbol.clone(),
                FontId::new(op_sz, FontFamily::Proportional),
                Color32::WHITE,
            );
            let op_w = op_galley.size().x;
            let op_h = op_galley.size().y;

            let scr_sz = (font_size * 0.70).max(9.5);
            let sup_m = sup
                .as_ref()
                .map(|s| measure_math(s, fonts, scr_sz, false));
            let sub_m = sub
                .as_ref()
                .map(|s| measure_math(s, fonts, scr_sz, false));

            if display {
                let w = op_w
                    .max(sup_m.as_ref().map_or(0.0, |m| m.width))
                    .max(sub_m.as_ref().map_or(0.0, |m| m.width))
                    + font_size * 0.3;
                let asc = op_h * 0.65 + sup_m.as_ref().map_or(0.0, |m| m.height() + 2.0);
                let desc = op_h * 0.35 + sub_m.as_ref().map_or(0.0, |m| m.height() + 2.0);
                BoxMetrics {
                    width: w,
                    ascent: asc,
                    descent: desc,
                }
            } else {
                let scr_w = sup_m
                    .as_ref()
                    .map_or(0.0, |m| m.width)
                    .max(sub_m.as_ref().map_or(0.0, |m| m.width));
                let asc = (op_h * 0.65).max(sup_m.as_ref().map_or(0.0, |m| op_h * 0.4 + m.height()));
                let desc =
                    (op_h * 0.35).max(sub_m.as_ref().map_or(0.0, |m| font_size * 0.15 + m.height() * 0.7));
                BoxMetrics {
                    width: op_w + scr_w + 4.0,
                    ascent: asc,
                    descent: desc,
                }
            }
        }
        MathNode::Accent { kind, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let extra_top = match kind {
                AccentKind::Underline => 0.0,
                AccentKind::Boxed => 5.0,
                _ => font_size * 0.28,
            };
            let extra_bot = match kind {
                AccentKind::Underline | AccentKind::Boxed => 5.0,
                _ => 0.0,
            };
            let extra_w = if *kind == AccentKind::Boxed { 10.0 } else { 2.0 };
            BoxMetrics {
                width: bm.width + extra_w,
                ascent: bm.ascent + extra_top,
                descent: bm.descent + extra_bot,
            }
        }
        MathNode::Delimited { left, right, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let dw_l = if left.is_empty() {
                0.0
            } else {
                font_size * 0.45
            };
            let dw_r = if right.is_empty() {
                0.0
            } else {
                font_size * 0.45
            };
            BoxMetrics {
                width: dw_l + bm.width + dw_r,
                ascent: bm.ascent + 2.0,
                descent: bm.descent + 2.0,
            }
        }
        MathNode::Matrix { left, right, rows } => {
            let (col_widths, row_metrics, total_w, total_h) =
                measure_matrix_grid(rows, fonts, font_size);
            let _ = (col_widths, row_metrics);
            let dw_l = if left.is_empty() {
                0.0
            } else {
                font_size * 0.55
            };
            let dw_r = if right.is_empty() {
                0.0
            } else {
                font_size * 0.55
            };
            BoxMetrics {
                width: dw_l + total_w + dw_r,
                ascent: total_h * 0.5 + font_size * 0.25,
                descent: (total_h * 0.5 - font_size * 0.25).max(font_size * 0.2),
            }
        }
    }
}

fn measure_matrix_grid(
    rows: &[Vec<MathNode>],
    fonts: &Fonts,
    font_size: f32,
) -> (Vec<f32>, Vec<(f32, f32)>, f32, f32) {
    let cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let mut col_widths = vec![0.0f32; cols];
    let mut row_metrics = vec![(font_size * 0.7, font_size * 0.3); rows.len()];

    for (r_idx, row) in rows.iter().enumerate() {
        let mut max_a = font_size * 0.7;
        let mut max_d = font_size * 0.3;
        for (c_idx, cell) in row.iter().enumerate() {
            let m = measure_math(cell, fonts, font_size * 0.92, false);
            col_widths[c_idx] = col_widths[c_idx].max(m.width);
            max_a = max_a.max(m.ascent);
            max_d = max_d.max(m.descent);
        }
        row_metrics[r_idx] = (max_a, max_d);
    }

    let col_gap = font_size * 0.75;
    let row_gap = font_size * 0.32;
    let total_w: f32 = col_widths.iter().sum::<f32>()
        + col_gap * (cols.saturating_sub(1) as f32)
        + font_size * 0.3;
    let total_h: f32 = row_metrics.iter().map(|(a, d)| a + d).sum::<f32>()
        + row_gap * (rows.len().saturating_sub(1) as f32);

    (col_widths, row_metrics, total_w, total_h)
}

/// Builds `egui::Shape`s for a `MathNode` given top-left `x` and `baseline_y`
/// without holding any `Painter` / `Context` write lock.
pub fn build_math_shapes(
    node: &MathNode,
    fonts: &Fonts,
    origin_x: f32,
    baseline_y: f32,
    font_size: f32,
    color: Color32,
    display: bool,
) -> Vec<Shape> {
    let mut shapes = Vec::new();
    collect_math_shapes(
        node,
        fonts,
        origin_x,
        baseline_y,
        font_size,
        color,
        display,
        &mut shapes,
    );
    shapes
}

fn collect_math_shapes(
    node: &MathNode,
    fonts: &Fonts,
    origin_x: f32,
    baseline_y: f32,
    font_size: f32,
    color: Color32,
    display: bool,
    shapes: &mut Vec<Shape>,
) -> f32 {
    match node {
        MathNode::Space(px) => *px * (font_size / 16.0),
        MathNode::Text {
            text,
            italic,
            bold,
            mono,
        } => {
            let family = pick_family(*bold, *mono);
            let mut job = LayoutJob::default();
            job.append(
                text,
                0.0,
                TextFormat {
                    font_id: FontId::new(font_size, family),
                    color,
                    italics: *italic && !*bold && !*mono,
                    ..Default::default()
                },
            );
            let galley = fonts.layout_job(job);
            let w = galley.size().x;
            let y = baseline_y - galley.size().y * 0.72;
            shapes.push(Shape::galley(pos2(origin_x, y), galley, color));
            w
        }
        MathNode::Operator(op) => {
            let padded = format!(" {op} ");
            let galley = fonts.layout_no_wrap(
                padded,
                FontId::new(font_size, FontFamily::Proportional),
                color,
            );
            let w = galley.size().x;
            let y = baseline_y - galley.size().y * 0.72;
            shapes.push(Shape::galley(pos2(origin_x, y), galley, color));
            w
        }
        MathNode::Row(items) => {
            let mut x = origin_x;
            for item in items {
                x += collect_math_shapes(
                    item,
                    fonts,
                    x,
                    baseline_y,
                    font_size,
                    color,
                    display,
                    shapes,
                );
            }
            x - origin_x
        }
        MathNode::Frac { num, den } => {
            let sub_sz = (font_size * 0.82).max(10.0);
            let nm = measure_math(num, fonts, sub_sz, false);
            let dm = measure_math(den, fonts, sub_sz, false);
            let total_w = nm.width.max(dm.width) + font_size * 0.45;
            let axis_y = baseline_y - font_size * 0.30;
            let gap = font_size * 0.16;

            let num_x = origin_x + (total_w - nm.width) * 0.5;
            let num_base_y = axis_y - gap - nm.descent;
            collect_math_shapes(num, fonts, num_x, num_base_y, sub_sz, color, false, shapes);

            let bar_stroke = Stroke::new((font_size * 0.065).clamp(1.0, 2.0), color);
            shapes.push(Shape::line_segment(
                [
                    pos2(origin_x + 2.0, axis_y),
                    pos2(origin_x + total_w - 2.0, axis_y),
                ],
                bar_stroke,
            ));

            let den_x = origin_x + (total_w - dm.width) * 0.5;
            let den_base_y = axis_y + gap + dm.ascent;
            collect_math_shapes(den, fonts, den_x, den_base_y, sub_sz, color, false, shapes);

            total_w
        }
        MathNode::Sqrt { index, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let idx_sz = (font_size * 0.60).max(9.0);
            let idx_w = if let Some(idx) = index {
                measure_math(idx, fonts, idx_sz, false).width
            } else {
                0.0
            };
            let hook_w = (font_size * 0.65).max(idx_w + 4.0);
            let top_y = baseline_y - bm.ascent - font_size * 0.16;
            let bot_y = baseline_y + bm.descent + font_size * 0.03;
            let total_w = hook_w + bm.width + font_size * 0.25;

            if let Some(idx) = index {
                collect_math_shapes(
                    idx,
                    fonts,
                    origin_x + 1.0,
                    top_y + (bot_y - top_y) * 0.42,
                    idx_sz,
                    color,
                    false,
                    shapes,
                );
            }

            let stroke = Stroke::new((font_size * 0.07).clamp(1.1, 2.2), color);
            let mid_y = top_y + (bot_y - top_y) * 0.56;
            let v_x = origin_x + hook_w * 0.55;
            let roof_start_x = origin_x + hook_w * 0.92;
            let end_x = origin_x + total_w - 2.0;

            shapes.push(Shape::line_segment(
                [pos2(origin_x + hook_w * 0.15, mid_y + 1.5), pos2(v_x, bot_y)],
                stroke,
            ));
            shapes.push(Shape::line_segment(
                [pos2(v_x, bot_y), pos2(roof_start_x, top_y)],
                stroke,
            ));
            shapes.push(Shape::line_segment(
                [pos2(roof_start_x, top_y), pos2(end_x, top_y)],
                stroke,
            ));

            collect_math_shapes(
                body,
                fonts,
                origin_x + hook_w + 2.0,
                baseline_y,
                font_size,
                color,
                display,
                shapes,
            );

            total_w
        }
        MathNode::Script { base, sup, sub } => {
            let bm = measure_math(base, fonts, font_size, display);
            collect_math_shapes(
                base,
                fonts,
                origin_x,
                baseline_y,
                font_size,
                color,
                display,
                shapes,
            );

            let scr_sz = (font_size * 0.70).max(9.5);
            let scr_x = origin_x + bm.width + 1.0;
            let mut max_scr_w = 0.0f32;

            if let Some(s) = sup {
                let sm = measure_math(s, fonts, scr_sz, false);
                let sup_base = baseline_y - bm.ascent * 0.52 - sm.descent * 0.3;
                let w = collect_math_shapes(s, fonts, scr_x, sup_base, scr_sz, color, false, shapes);
                max_scr_w = max_scr_w.max(w);
            }
            if let Some(s) = sub {
                let sm = measure_math(s, fonts, scr_sz, false);
                let sub_base = baseline_y + font_size * 0.25 + sm.ascent * 0.35;
                let w = collect_math_shapes(s, fonts, scr_x, sub_base, scr_sz, color, false, shapes);
                max_scr_w = max_scr_w.max(w);
            }

            bm.width + max_scr_w + 1.5
        }
        MathNode::BigOp {
            symbol,
            is_word,
            sup,
            sub,
        } => {
            let op_sz = if *is_word {
                font_size
            } else if display {
                font_size * 1.45
            } else {
                font_size * 1.15
            };
            let op_galley = fonts.layout_no_wrap(
                symbol.clone(),
                FontId::new(op_sz, FontFamily::Proportional),
                color,
            );
            let op_w = op_galley.size().x;
            let op_h = op_galley.size().y;

            let scr_sz = (font_size * 0.70).max(9.5);
            let sup_m = sup.as_ref().map(|s| measure_math(s, fonts, scr_sz, false));
            let sub_m = sub.as_ref().map(|s| measure_math(s, fonts, scr_sz, false));

            if display {
                let total_w = op_w
                    .max(sup_m.as_ref().map_or(0.0, |m| m.width))
                    .max(sub_m.as_ref().map_or(0.0, |m| m.width))
                    + font_size * 0.3;
                let op_x = origin_x + (total_w - op_w) * 0.5;
                let op_y = baseline_y - op_h * 0.65;
                shapes.push(Shape::galley(pos2(op_x, op_y), op_galley, color));

                if let (Some(s), Some(sm)) = (sup, &sup_m) {
                    let sx = origin_x + (total_w - sm.width) * 0.5;
                    let sb = op_y - sm.descent - 1.5;
                    collect_math_shapes(s, fonts, sx, sb, scr_sz, color, false, shapes);
                }
                if let (Some(s), Some(sm)) = (sub, &sub_m) {
                    let sx = origin_x + (total_w - sm.width) * 0.5;
                    let sb = op_y + op_h + sm.ascent + 1.5;
                    collect_math_shapes(s, fonts, sx, sb, scr_sz, color, false, shapes);
                }

                total_w
            } else {
                let op_y = baseline_y - op_h * 0.65;
                shapes.push(Shape::galley(pos2(origin_x, op_y), op_galley, color));
                let scr_x = origin_x + op_w + 2.0;
                let mut max_w = 0.0f32;
                if let (Some(s), Some(_)) = (sup, &sup_m) {
                    let sb = baseline_y - op_h * 0.35;
                    max_w = max_w.max(collect_math_shapes(
                        s, fonts, scr_x, sb, scr_sz, color, false, shapes,
                    ));
                }
                if let (Some(s), Some(sm)) = (sub, &sub_m) {
                    let sb = baseline_y + font_size * 0.22 + sm.ascent * 0.3;
                    max_w = max_w.max(collect_math_shapes(
                        s, fonts, scr_x, sb, scr_sz, color, false, shapes,
                    ));
                }
                op_w + max_w + 4.0
            }
        }
        MathNode::Accent { kind, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let pad_x = if *kind == AccentKind::Boxed { 5.0 } else { 1.0 };
            collect_math_shapes(
                body,
                fonts,
                origin_x + pad_x,
                baseline_y,
                font_size,
                color,
                display,
                shapes,
            );

            let top_y = baseline_y - bm.ascent - 2.0;
            let bot_y = baseline_y + bm.descent + 2.0;
            let cx = origin_x + pad_x + bm.width * 0.5;
            let stroke = Stroke::new((font_size * 0.065).clamp(1.0, 2.0), color);

            match kind {
                AccentKind::Hat => {
                    let hw = (bm.width * 0.42).max(4.0);
                    shapes.push(Shape::line_segment(
                        [pos2(cx - hw, top_y + 1.0), pos2(cx, top_y - 4.0)],
                        stroke,
                    ));
                    shapes.push(Shape::line_segment(
                        [pos2(cx, top_y - 4.0), pos2(cx + hw, top_y + 1.0)],
                        stroke,
                    ));
                }
                AccentKind::Bar | AccentKind::Overline => {
                    shapes.push(Shape::line_segment(
                        [
                            pos2(origin_x + pad_x, top_y),
                            pos2(origin_x + pad_x + bm.width, top_y),
                        ],
                        stroke,
                    ));
                }
                AccentKind::Underline => {
                    shapes.push(Shape::line_segment(
                        [
                            pos2(origin_x + pad_x, bot_y),
                            pos2(origin_x + pad_x + bm.width, bot_y),
                        ],
                        stroke,
                    ));
                }
                AccentKind::Vec => {
                    let x0 = origin_x + pad_x;
                    let x1 = origin_x + pad_x + bm.width.max(8.0);
                    shapes.push(Shape::line_segment([pos2(x0, top_y), pos2(x1, top_y)], stroke));
                    shapes.push(Shape::line_segment(
                        [pos2(x1 - 3.5, top_y - 2.5), pos2(x1, top_y)],
                        stroke,
                    ));
                    shapes.push(Shape::line_segment(
                        [pos2(x1 - 3.5, top_y + 2.5), pos2(x1, top_y)],
                        stroke,
                    ));
                }
                AccentKind::Tilde => {
                    let tg = fonts.layout_no_wrap(
                        "~".to_string(),
                        FontId::new(font_size * 0.85, FontFamily::Proportional),
                        color,
                    );
                    let tx = cx - tg.size().x * 0.5;
                    let ty = top_y - tg.size().y * 0.7;
                    shapes.push(Shape::galley(pos2(tx, ty), tg, color));
                }
                AccentKind::Dot => {
                    shapes.push(Shape::circle_filled(pos2(cx, top_y - 1.5), 1.6, color));
                }
                AccentKind::Ddot => {
                    shapes.push(Shape::circle_filled(
                        pos2(cx - 2.6, top_y - 1.5),
                        1.5,
                        color,
                    ));
                    shapes.push(Shape::circle_filled(
                        pos2(cx + 2.6, top_y - 1.5),
                        1.5,
                        color,
                    ));
                }
                AccentKind::Boxed => {
                    let rect = Rect::from_min_max(
                        pos2(origin_x + 1.0, top_y - 2.0),
                        pos2(origin_x + pad_x * 2.0 + bm.width - 1.0, bot_y + 2.0),
                    );
                    shapes.push(Shape::rect_stroke(rect, 2.0, stroke, StrokeKind::Middle));
                }
            }

            bm.width + pad_x * 2.0
        }
        MathNode::Delimited { left, right, body } => {
            let bm = measure_math(body, fonts, font_size, display);
            let top_y = baseline_y - bm.ascent - 1.5;
            let bot_y = baseline_y + bm.descent + 1.5;
            let dw_l = if left.is_empty() {
                0.0
            } else {
                font_size * 0.45
            };
            let dw_r = if right.is_empty() {
                0.0
            } else {
                font_size * 0.45
            };

            if !left.is_empty() {
                push_delimiter_shapes(shapes, fonts, left, origin_x, top_y, bot_y, dw_l, color);
            }
            collect_math_shapes(
                body,
                fonts,
                origin_x + dw_l,
                baseline_y,
                font_size,
                color,
                display,
                shapes,
            );
            if !right.is_empty() {
                push_delimiter_shapes(
                    shapes,
                    fonts,
                    right,
                    origin_x + dw_l + bm.width,
                    top_y,
                    bot_y,
                    dw_r,
                    color,
                );
            }

            dw_l + bm.width + dw_r
        }
        MathNode::Matrix { left, right, rows } => {
            let (col_widths, row_metrics, total_w, total_h) =
                measure_matrix_grid(rows, fonts, font_size);
            let dw_l = if left.is_empty() {
                0.0
            } else {
                font_size * 0.55
            };
            let dw_r = if right.is_empty() {
                0.0
            } else {
                font_size * 0.55
            };

            let axis_y = baseline_y - font_size * 0.25;
            let top_y = axis_y - total_h * 0.5;
            let bot_y = axis_y + total_h * 0.5;

            if !left.is_empty() {
                push_delimiter_shapes(
                    shapes,
                    fonts,
                    left,
                    origin_x,
                    top_y - 2.0,
                    bot_y + 2.0,
                    dw_l,
                    color,
                );
            }

            let col_gap = font_size * 0.75;
            let row_gap = font_size * 0.32;
            let mut cur_y = top_y;
            for (r_idx, row) in rows.iter().enumerate() {
                let (asc, desc) = row_metrics[r_idx];
                let row_base_y = cur_y + asc;
                let mut cur_x = origin_x + dw_l + font_size * 0.15;
                for (c_idx, cell) in row.iter().enumerate() {
                    let cell_m = measure_math(cell, fonts, font_size * 0.92, false);
                    let cell_x = cur_x + (col_widths[c_idx] - cell_m.width) * 0.5;
                    collect_math_shapes(
                        cell,
                        fonts,
                        cell_x,
                        row_base_y,
                        font_size * 0.92,
                        color,
                        false,
                        shapes,
                    );
                    cur_x += col_widths[c_idx] + col_gap;
                }
                cur_y += asc + desc + row_gap;
            }

            if !right.is_empty() {
                push_delimiter_shapes(
                    shapes,
                    fonts,
                    right,
                    origin_x + dw_l + total_w,
                    top_y - 2.0,
                    bot_y + 2.0,
                    dw_r,
                    color,
                );
            }

            dw_l + total_w + dw_r
        }
    }
}

fn push_delimiter_shapes(
    shapes: &mut Vec<Shape>,
    fonts: &Fonts,
    delim: &str,
    x: f32,
    top_y: f32,
    bot_y: f32,
    w: f32,
    color: Color32,
) {
    let stroke = Stroke::new(1.4, color);
    let mid_y = (top_y + bot_y) * 0.5;
    let h = (bot_y - top_y).max(8.0);
    let pad = 2.5;

    match delim {
        "[" => {
            let rx = x + w - pad;
            let lx = x + pad;
            shapes.push(Shape::line_segment([pos2(rx, top_y), pos2(lx, top_y)], stroke));
            shapes.push(Shape::line_segment([pos2(lx, top_y), pos2(lx, bot_y)], stroke));
            shapes.push(Shape::line_segment([pos2(lx, bot_y), pos2(rx, bot_y)], stroke));
        }
        "]" => {
            let rx = x + w - pad;
            let lx = x + pad;
            shapes.push(Shape::line_segment([pos2(lx, top_y), pos2(rx, top_y)], stroke));
            shapes.push(Shape::line_segment([pos2(rx, top_y), pos2(rx, bot_y)], stroke));
            shapes.push(Shape::line_segment([pos2(rx, bot_y), pos2(lx, bot_y)], stroke));
        }
        "(" => {
            let pts = quadratic_arc(
                pos2(x + w - pad, top_y),
                pos2(x + pad * 0.4, mid_y),
                pos2(x + w - pad, bot_y),
                12,
            );
            shapes.push(Shape::line(pts, stroke));
        }
        ")" => {
            let pts = quadratic_arc(
                pos2(x + pad, top_y),
                pos2(x + w - pad * 0.4, mid_y),
                pos2(x + pad, bot_y),
                12,
            );
            shapes.push(Shape::line(pts, stroke));
        }
        "{" => {
            let cx = x + w * 0.55;
            let lx = x + pad;
            let rx = x + w - pad;
            let pts = vec![
                pos2(rx, top_y),
                pos2(cx, top_y + h * 0.08),
                pos2(cx, mid_y - h * 0.08),
                pos2(lx, mid_y),
                pos2(cx, mid_y + h * 0.08),
                pos2(cx, bot_y - h * 0.08),
                pos2(rx, bot_y),
            ];
            shapes.push(Shape::line(pts, stroke));
        }
        "}" => {
            let cx = x + w * 0.45;
            let lx = x + pad;
            let rx = x + w - pad;
            let pts = vec![
                pos2(lx, top_y),
                pos2(cx, top_y + h * 0.08),
                pos2(cx, mid_y - h * 0.08),
                pos2(rx, mid_y),
                pos2(cx, mid_y + h * 0.08),
                pos2(cx, bot_y - h * 0.08),
                pos2(lx, bot_y),
            ];
            shapes.push(Shape::line(pts, stroke));
        }
        "|" => {
            let cx = x + w * 0.5;
            shapes.push(Shape::line_segment([pos2(cx, top_y), pos2(cx, bot_y)], stroke));
        }
        "‖" => {
            let cx = x + w * 0.5;
            shapes.push(Shape::line_segment(
                [pos2(cx - 1.8, top_y), pos2(cx - 1.8, bot_y)],
                stroke,
            ));
            shapes.push(Shape::line_segment(
                [pos2(cx + 1.8, top_y), pos2(cx + 1.8, bot_y)],
                stroke,
            ));
        }
        _ => {
            let dg = fonts.layout_no_wrap(
                delim.to_string(),
                FontId::new(h.min(26.0), FontFamily::Proportional),
                color,
            );
            let dx = x + (w - dg.size().x) * 0.5;
            let dy = mid_y - dg.size().y * 0.5;
            shapes.push(Shape::galley(pos2(dx, dy), dg, color));
        }
    }
}

fn quadratic_arc(p0: Pos2, p1: Pos2, p2: Pos2, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let u = 1.0 - t;
            pos2(
                u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
                u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
            )
        })
        .collect()
}

fn pick_family(bold: bool, mono: bool) -> FontFamily {
    if mono {
        FontFamily::Monospace
    } else if bold {
        FontFamily::Name("Bold".into())
    } else {
        FontFamily::Proportional
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frac_sqrt_and_scripts() {
        let ast = parse_latex(r"\frac{-b \pm \sqrt{b^2 - 4ac}}{2a}");
        assert!(matches!(ast, MathNode::Frac { .. }));
    }

    #[test]
    fn parses_matrix_environment() {
        let ast = parse_latex(r"\begin{pmatrix} a & b \\ c & d \end{pmatrix}");
        let MathNode::Matrix { left, right, rows } = ast else {
            panic!("expected matrix");
        };
        assert_eq!(left, "(");
        assert_eq!(right, ")");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].len(), 2);
    }

    #[test]
    fn parses_big_op_with_limits() {
        let ast = parse_latex(r"\sum_{i=1}^{n} i^2");
        let MathNode::Row(items) = ast else {
            panic!("expected row");
        };
        assert!(matches!(
            &items[0],
            MathNode::BigOp {
                symbol,
                sup: Some(_),
                sub: Some(_),
                ..
            } if symbol == "∑"
        ));
    }
}
