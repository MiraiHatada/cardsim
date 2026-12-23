//! GitHub Primer の色の段。Primer Primitives の番号と値をそのまま使う。
//!
//! 段の番号は `base.color.<色相>.<番号>` に従う。どのテーマも0が最も明るい。ただし暗いテーマでは灰の0が最も暗い。
//! 用途の名前は借りない。どの役割にどの段を使うかは [`crate::palette`] が決める。
//! ここに無い色は作らない。
//!
//! 出典：<https://github.com/primer/primitives>（`9bbd9740e9177a393d60d83087a6c51a96dedffd`）。
//!
//! ```text
//! The MIT License (MIT)
//!
//! Copyright (c) 2018 GitHub Inc.
//!
//! Permission is hereby granted, free of charge, to any person obtaining a copy
//! of this software and associated documentation files (the "Software"), to deal
//! in the Software without restriction, including without limitation the rights
//! to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
//! copies of the Software, and to permit persons to whom the Software is
//! furnished to do so, subject to the following conditions:
//!
//! The above copyright notice and this permission notice shall be included in all
//! copies or substantial portions of the Software.
//!
//! THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
//! IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
//! FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
//! AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
//! LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
//! OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
//! SOFTWARE.
//! ```

use gpui_kit::Rgba;

/// `0xrrggbb` の不透明な色。
const fn hex(value: u32) -> Rgba {
    Rgba {
        r: ((value >> 16) & 0xff) as f32 / 255.0,
        g: ((value >> 8) & 0xff) as f32 / 255.0,
        b: (value & 0xff) as f32 / 255.0,
        a: 1.0,
    }
}

const fn steps<const N: usize>(values: [u32; N]) -> [Rgba; N] {
    let mut colors = [hex(0); N];
    let mut i = 0;
    while i < N {
        colors[i] = hex(values[i]);
        i += 1;
    }
    colors
}

/// テーマごとの色の段。
pub(crate) struct Scale {
    pub neutral: [Rgba; 14],
    pub blue: [Rgba; 10],
    pub green: [Rgba; 10],
    pub yellow: [Rgba; 10],
    pub orange: [Rgba; 10],
    pub red: [Rgba; 10],
    pub purple: [Rgba; 10],
    pub pink: [Rgba; 10],
    /// 強調の字の色（`fgColor.accent`）。暗の2つでは `blue` の段に無い値。
    pub accent: Rgba,
}

/// GitHub Dark。
pub(crate) const DARK: Scale = Scale {
    neutral: steps([
        0x010409, 0x0d1117, 0x151b23, 0x212830, 0x262c36, 0x2a313c, 0x2f3742, 0x3d444d, 0x656c76,
        0x9198a1, 0xb7bdc8, 0xd1d7e0, 0xf0f6fc, 0xffffff,
    ]),
    blue: steps([
        0xcae8ff, 0xa5d6ff, 0x79c0ff, 0x58a6ff, 0x388bfd, 0x1f6feb, 0x1158c7, 0x0d419d, 0x0c2d6b,
        0x051d4d,
    ]),
    green: steps([
        0xaff5b4, 0x7ee787, 0x56d364, 0x3fb950, 0x2ea043, 0x238636, 0x196c2e, 0x0f5323, 0x033a16,
        0x04260f,
    ]),
    yellow: steps([
        0xf8e3a1, 0xf2cc60, 0xe3b341, 0xd29922, 0xbb8009, 0x9e6a03, 0x845306, 0x693e00, 0x4b2900,
        0x341a00,
    ]),
    orange: steps([
        0xffdfb6, 0xffc680, 0xffa657, 0xf0883e, 0xdb6d28, 0xbd561d, 0x9b4215, 0x762d0a, 0x5a1e02,
        0x3d1300,
    ]),
    red: steps([
        0xffdcd7, 0xffc1ba, 0xffa198, 0xff7b72, 0xf85149, 0xda3633, 0xb62324, 0x8e1519, 0x67060c,
        0x490202,
    ]),
    purple: steps([
        0xeddeff, 0xe2c5ff, 0xd2a8ff, 0xbe8fff, 0xab7df8, 0x8957e5, 0x6e40c9, 0x553098, 0x3c1e70,
        0x271052,
    ]),
    pink: steps([
        0xffdaec, 0xffbedd, 0xff9bce, 0xf778ba, 0xdb61a2, 0xbf4b8a, 0x9e3670, 0x7d2457, 0x5e103e,
        0x42062a,
    ]),
    accent: hex(0x4493f8),
};

/// GitHub Dark Dimmed。Primer では GitHub Dark と同じ灰の段から別の番号を選ぶ。
pub(crate) const DARK_DIMMED: Scale = Scale {
    neutral: DARK.neutral,
    blue: steps([
        0xc6e6ff, 0x96d0ff, 0x6cb6ff, 0x539bf5, 0x4184e4, 0x316dca, 0x255ab2, 0x1b4b91, 0x143d79,
        0x0f2d5c,
    ]),
    green: steps([
        0xb4f1b4, 0x8ddb8c, 0x6bc46d, 0x57ab5a, 0x46954a, 0x347d39, 0x2b6a30, 0x245829, 0x1b4721,
        0x113417,
    ]),
    yellow: steps([
        0xfbe090, 0xeac55f, 0xdaaa3f, 0xc69026, 0xae7c14, 0x966600, 0x805400, 0x6c4400, 0x593600,
        0x452700,
    ]),
    orange: steps([
        0xffddb0, 0xffbc6f, 0xf69d50, 0xe0823d, 0xcc6b2c, 0xae5622, 0x94471b, 0x7f3913, 0x682d0f,
        0x4d210c,
    ]),
    red: steps([
        0xffd8d3, 0xffb8b0, 0xff938a, 0xf47067, 0xe5534b, 0xc93c37, 0xad2e2c, 0x922323, 0x78191b,
        0x5d0f12,
    ]),
    purple: steps([
        0xeedcff, 0xdcbdfb, 0xdcbdfb, 0xb083f0, 0x986ee2, 0x8256d0, 0x6b44bc, 0x5936a2, 0x472c82,
        0x352160,
    ]),
    pink: steps([
        0xffd7eb, 0xffb3d8, 0xfc8dc7, 0xe275ad, 0xc96198, 0xae4c82, 0x983b6e, 0x7e325a, 0x69264a,
        0x551639,
    ]),
    accent: hex(0x478be6),
};

/// GitHub Light。
pub(crate) const LIGHT: Scale = Scale {
    neutral: steps([
        0xffffff, 0xf6f8fa, 0xeff2f5, 0xe6eaef, 0xe0e6eb, 0xdae0e7, 0xd1d9e0, 0xc8d1da, 0x818b98,
        0x59636e, 0x454c54, 0x393f46, 0x25292e, 0x1f2328,
    ]),
    blue: steps([
        0xddf4ff, 0xb6e3ff, 0x80ccff, 0x54aeff, 0x218bff, 0x0969da, 0x0550ae, 0x033d8b, 0x0a3069,
        0x002155,
    ]),
    green: steps([
        0xdafbe1, 0xaceebb, 0x6fdd8b, 0x4ac26b, 0x2da44e, 0x1a7f37, 0x116329, 0x044f1e, 0x003d16,
        0x002d11,
    ]),
    yellow: steps([
        0xfff8c5, 0xfae17d, 0xeac54f, 0xd4a72c, 0xbf8700, 0x9a6700, 0x7d4e00, 0x633c01, 0x4d2d00,
        0x3b2300,
    ]),
    orange: steps([
        0xfff1e5, 0xffd8b5, 0xffb77c, 0xfb8f44, 0xe16f24, 0xbc4c00, 0x953800, 0x762c00, 0x5c2200,
        0x471700,
    ]),
    red: steps([
        0xffebe9, 0xffcecb, 0xffaba8, 0xff8182, 0xfa4549, 0xcf222e, 0xa40e26, 0x82071e, 0x660018,
        0x4c0014,
    ]),
    purple: steps([
        0xfbefff, 0xecd8ff, 0xd8b9ff, 0xc297ff, 0xa475f9, 0x8250df, 0x6639ba, 0x512a97, 0x3e1f79,
        0x2e1461,
    ]),
    pink: steps([
        0xffeff7, 0xffd3eb, 0xffadda, 0xff80c8, 0xe85aad, 0xbf3989, 0x99286e, 0x772057, 0x611347,
        0x4d0336,
    ]),
    accent: hex(0x0969da),
};
