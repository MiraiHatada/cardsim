//! 文を読むカーソル。

#[derive(Clone, Copy)]
pub struct Cur<'a> {
    s: &'a str,
}

impl<'a> Cur<'a> {
    pub fn new(s: &'a str) -> Self {
        Cur { s: s.trim_start() }
    }

    pub fn rest(&self) -> &'a str {
        self.s
    }

    pub fn done(&self) -> bool {
        self.s.trim().is_empty()
    }

    pub fn eat(&mut self, lit: &str) -> bool {
        match self.s.strip_prefix(lit) {
            Some(rest) => {
                self.s = rest;
                true
            }
            None => false,
        }
    }

    pub fn peek(&self, lit: &str) -> bool {
        self.s.starts_with(lit)
    }

    pub fn skip_ws(&mut self) {
        self.s = self
            .s
            .trim_start_matches(|c: char| c.is_whitespace() || c == '　');
    }

    pub fn consume_all(&mut self) {
        self.s = "";
    }

    pub fn take_u8(&mut self) -> Option<u8> {
        let digits = self.s.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let (num, rest) = self.s.split_at(digits);
        let value = num.parse().ok()?;
        self.s = rest;
        Some(value)
    }

    /// 「【…】」 → トークンの中身。
    pub fn take_tag(&mut self) -> Option<&'a str> {
        let rest = self.s.strip_prefix('【')?;
        let end = rest.find('】')?;
        let token = &rest[..end];
        self.s = &rest[end + '】'.len_utf8()..];
        Some(token)
    }

    /// 「「…」」 → 中身（入れ子の括弧もよい）。
    pub fn take_quoted(&mut self) -> Option<&'a str> {
        let rest = self.s.strip_prefix('「')?;
        let mut depth = 1;
        for (i, c) in rest.char_indices() {
            match c {
                '「' => depth += 1,
                '」' => {
                    depth -= 1;
                    if depth == 0 {
                        self.s = &rest[i + c.len_utf8()..];
                        return Some(&rest[..i]);
                    }
                }
                _ => {}
            }
        }
        None
    }
}
