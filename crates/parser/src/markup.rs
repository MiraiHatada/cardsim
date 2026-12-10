//! サイトの効果文のマークアップを区間（「`<hr>`」＝能力1つ）と行に分ける。行が進化専用（`<ev>`）か超進化専用（`<sev>`）かを覚える。
//! 色のタグと `<ridx=…>` は落とす。

/// 文字の1行と、進化専用の区間の中にあるか。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Line {
    pub text: String,
    pub ev: bool,
    pub sev: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Segment {
    pub lines: Vec<Line>,
}

impl Segment {
    /// すべての行。`\n` でつなぐ（マークアップは落としてある）。
    pub(crate) fn text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// 素の行（進化専用でない行）。`\n` でつなぐ。
    pub(crate) fn base_text(&self) -> String {
        self.lines
            .iter()
            .filter(|l| !l.ev && !l.sev)
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Markup {
    pub segments: Vec<Segment>,
}

impl Markup {
    pub(crate) fn parse(text: &str) -> Self {
        let mut segments = Vec::new();
        let mut lines = Vec::new();
        let mut line = String::new();
        let mut ev = false;
        let mut sev = false;

        let end_line = |lines: &mut Vec<Line>, line: &mut String, ev: bool, sev: bool| {
            lines.push(Line {
                text: std::mem::take(line),
                ev,
                sev,
            });
        };

        let mut rest = text;
        while let Some(c) = rest.chars().next() {
            match c {
                '<' => {
                    let Some(end) = rest.find('>') else {
                        line.push_str(rest);
                        break;
                    };
                    let inner = &rest[1..end];
                    match inner {
                        "ev" => ev = true,
                        "/ev" => ev = false,
                        "sev" => sev = true,
                        "/sev" => sev = false,
                        "hr" => {
                            end_line(&mut lines, &mut line, ev, sev);
                            // `<hr>` の前の改行が空の最後の行を残す。
                            if lines.last().is_some_and(|l| l.text.trim().is_empty()) {
                                lines.pop();
                            }
                            segments.push(Segment {
                                lines: std::mem::take(&mut lines),
                            });
                        }
                        t if t.starts_with("color") || t == "/color" => {}
                        t if t.starts_with("ridx") || t == "/ridx" => {}
                        _ => {}
                    }
                    rest = &rest[end + 1..];
                }
                '\n' => {
                    end_line(&mut lines, &mut line, ev, sev);
                    rest = &rest[1..];
                }
                _ => {
                    line.push(c);
                    rest = &rest[c.len_utf8()..];
                }
            }
        }
        end_line(&mut lines, &mut line, ev, sev);
        if lines.iter().any(|l| !l.text.trim().is_empty()) {
            segments.push(Segment { lines });
        }
        Markup { segments }
    }
}
