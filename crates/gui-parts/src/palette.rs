//! 画面の配色。明と暗の2つのテーマの値を持つ。
//!
//! 色は意味の名前で持ち、画面のコードは [`current`] が返す配色から取る。
//! 値は画面の見本の `tokens.css` に揃える。

use cardsim_app::Theme;
use gpui_kit::component::{Theme as ComponentTheme, ThemeMode};
use gpui_kit::{App, Global, Rgba};

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    rgba(r, g, b, 255)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    Rgba {
        r: r as f32 / 255.0,
        g: g as f32 / 255.0,
        b: b as f32 / 255.0,
        a: a as f32 / 255.0,
    }
}

/// 画面の色。名前は使う場所ではなく意味を表す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Rgba,
    pub side: Rgba,
    pub panel: Rgba,
    /// カードの地と段の地。
    pub panel2: Rgba,
    pub panel_active: Rgba,
    pub border: Rgba,
    /// 枠を描かないときの `border`（不透明度0）。
    pub border_none: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// 見出しと強調の青。
    pub header: Rgba,
    /// 手番、選んだ手、結果。
    pub accent: Rgba,
    pub notice: Rgba,
    /// 誤りの帯の地と下の線。帯の左の線と印は `down`。
    pub error_background: Rgba,
    pub error_line: Rgba,
    pub life: Rgba,
    pub pp: Rgba,
    /// カードの裏の縞。
    pub card_back: Rgba,
    pub card_back_dark: Rgba,
    pub placeholder: Rgba,
    pub overlay: Rgba,
    /// 行動済みのカードの絵に重ねる黒。
    pub dim: Rgba,
    /// 進化の飾りと段の黄。
    pub evolved: Rgba,
    /// 進化の段の下の色。
    pub evolved_strip: Rgba,
    /// 超進化の飾りと段の紫。
    pub super_evolved: Rgba,
    /// 超進化の段の下の色。
    pub super_strip: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    /// 対戦画面：行動の起点にできるカードの枠。
    pub source: Rgba,
    /// 対戦画面：選んだカード。
    pub picked: Rgba,
    /// 対戦画面：行き先・選べる対象（点滅させる）。
    pub target: Rgba,
    /// 対戦画面：ドラッグ中に指している落とし先。
    pub drop_hover: Rgba,
    /// 対戦画面：マリガンで戻すカード。
    pub swap: Rgba,
    /// 対戦画面：増えた攻撃力・体力の緑と、減った赤。
    pub up: Rgba,
    pub down: Rgba,
    /// 対戦画面：コストの丸。地・輪・字と、減ったとき・増えたときの色。
    pub cost: Rgba,
    pub cost_ring: Rgba,
    pub cost_text: Rgba,
    pub cost_up: Rgba,
    pub cost_up_ring: Rgba,
    pub cost_up_text: Rgba,
    pub cost_down_ring: Rgba,
    pub cost_down_text: Rgba,
    /// 対戦画面：絵に重ねるキーワードの札の地と字。
    pub keyword_back: Rgba,
    pub keyword_on_art: Rgba,
    /// 対戦画面：ツールバー・下のパネル・ステータスバーの背景と、ツールバーの記号。
    pub toolbar: Rgba,
    pub dock: Rgba,
    pub status_bar: Rgba,
    pub tool_icon: Rgba,
    /// 対戦画面：選んだ思考の候補と、その棒。
    pub candidate: Rgba,
    pub bar_track: Rgba,
    /// 対戦画面：メニューバーの背景と開いているメニューの見出し。
    pub menu_bar: Rgba,
    pub menu_open: Rgba,
    /// タブの並びの地と、後ろのタブにマウスを乗せたときの地。
    pub tab: Rgba,
    pub tab_hover: Rgba,
    /// タブの印の枠にマウスを乗せたときの地。
    pub mark_hover: Rgba,
    /// 対戦画面：読み筋の相手の手を示す色。体力の赤と系統を分ける。
    pub opponent_move: Rgba,
    /// 一覧で、先攻の列と後攻の列を見分ける薄い地。選んだ行の色が透けるように重ねる。
    pub seat_first: Rgba,
    pub seat_second: Rgba,
}

impl Palette {
    /// テーマの配色。
    pub fn of(theme: Theme) -> &'static Palette {
        match theme {
            Theme::Light => &LIGHT,
            Theme::Dark => &DARK,
        }
    }
}

/// 明の配色。灰色の背景と青の強調。
pub const LIGHT: Palette = Palette {
    background: rgb(0xec, 0xec, 0xec),
    side: rgb(0xe6, 0xe6, 0xe6),
    panel: rgb(0xff, 0xff, 0xff),
    panel2: rgb(0xf4, 0xf4, 0xf4),
    panel_active: rgb(0xdd, 0xe6, 0xf4),
    border: rgb(0xc4, 0xc4, 0xc4),
    border_none: rgba(0xc4, 0xc4, 0xc4, 0),
    text: rgb(0x1e, 0x1e, 0x1e),
    muted: rgb(0x6b, 0x6b, 0x6b),
    header: rgb(0x1f, 0x4e, 0x9c),
    accent: rgb(0x1f, 0x4e, 0x9c),
    notice: rgb(0xa0, 0x7c, 0x00),
    error_background: rgb(0xfd, 0xec, 0xea),
    error_line: rgb(0xe9, 0xb8, 0xb3),
    life: rgb(0x2e, 0x7d, 0x32),
    pp: rgb(0x1f, 0x4e, 0x9c),
    card_back: rgb(0x9a, 0xa6, 0xb8),
    card_back_dark: rgb(0x8c, 0x98, 0xab),
    placeholder: rgb(0xe0, 0xe0, 0xe0),
    overlay: rgba(0, 0, 0, 96),
    dim: rgba(0, 0, 0, 148),
    evolved: rgb(0xa0, 0x7c, 0x00),
    evolved_strip: rgb(0xec, 0xd9, 0x8c),
    super_evolved: rgb(0x7b, 0x3f, 0xa0),
    super_strip: rgb(0xd9, 0xc0, 0xea),
    selected: rgb(0xdb, 0xe5, 0xf5),
    hover: rgb(0xee, 0xf2, 0xf8),
    source: rgb(0x2e, 0x7d, 0x32),
    picked: rgb(0x1f, 0x4e, 0x9c),
    target: rgb(0xc2, 0x5a, 0x00),
    drop_hover: rgba(194, 90, 0, 50),
    swap: rgb(0xb3, 0x26, 0x1e),
    up: rgb(0x2e, 0x7d, 0x32),
    down: rgb(0xc6, 0x28, 0x28),
    cost: rgb(0x2f, 0x6f, 0x3e),
    cost_ring: rgba(0xbe, 0xe6, 0xbe, 140),
    cost_text: rgb(0xff, 0xff, 0xff),
    cost_up: rgb(0x3e, 0x9a, 0x50),
    cost_up_ring: rgb(0xd7, 0xff, 0x8a),
    cost_up_text: rgb(0xea, 0xff, 0xb0),
    cost_down_ring: rgb(0xff, 0xc9, 0xa8),
    cost_down_text: rgb(0xff, 0xc9, 0xa8),
    keyword_back: rgba(0, 0, 0, 204),
    keyword_on_art: rgb(0xd2, 0xbd, 0x6e),
    toolbar: rgb(0xf2, 0xf2, 0xf2),
    dock: rgb(0xf2, 0xf2, 0xf2),
    status_bar: rgb(0xe2, 0xe2, 0xe2),
    tool_icon: rgb(0x3c, 0x3c, 0x3c),
    candidate: rgba(31, 78, 156, 26),
    bar_track: rgb(0xdc, 0xdc, 0xdc),
    menu_bar: rgb(0xf6, 0xf6, 0xf6),
    menu_open: rgb(0xdd, 0xe6, 0xf4),
    tab: rgb(0xeb, 0xeb, 0xeb),
    tab_hover: rgb(0xf2, 0xf2, 0xf2),
    mark_hover: rgba(0, 0, 0, 23),
    opponent_move: rgb(0x7a, 0x4f, 0x8f),
    seat_first: rgba(0xc8, 0x82, 0x00, 20),
    seat_second: rgba(0x7b, 0x3f, 0xa0, 16),
};

/// 暗の配色。無彩色の背景と青の強調。
pub const DARK: Palette = Palette {
    background: rgb(0x1f, 0x1f, 0x1f),
    side: rgb(0x23, 0x23, 0x23),
    panel: rgb(0x2a, 0x2a, 0x2a),
    panel2: rgb(0x30, 0x30, 0x30),
    panel_active: rgb(0x2f, 0x35, 0x40),
    border: rgb(0x3d, 0x3d, 0x3d),
    border_none: rgba(0x3d, 0x3d, 0x3d, 0),
    text: rgb(0xd4, 0xd4, 0xd4),
    muted: rgb(0x8f, 0x8f, 0x8f),
    header: rgb(0x7a, 0xa2, 0xdc),
    accent: rgb(0x7a, 0xa2, 0xdc),
    notice: rgb(0xd2, 0xbd, 0x6e),
    error_background: rgb(0x43, 0x2b, 0x29),
    error_line: rgb(0x6b, 0x42, 0x3e),
    life: rgb(0x74, 0xad, 0x78),
    pp: rgb(0x7a, 0xa2, 0xdc),
    card_back: rgb(0x4a, 0x54, 0x66),
    card_back_dark: rgb(0x42, 0x4c, 0x5d),
    placeholder: rgb(0x2e, 0x2e, 0x2e),
    overlay: rgba(0, 0, 0, 170),
    dim: rgba(0, 0, 0, 148),
    evolved: rgb(0xd2, 0xbd, 0x6e),
    evolved_strip: rgb(0x5e, 0x4f, 0x1c),
    super_evolved: rgb(0xb4, 0x8a, 0xd0),
    super_strip: rgb(0x54, 0x39, 0x6f),
    selected: rgb(0x2f, 0x35, 0x40),
    hover: rgb(0x30, 0x30, 0x30),
    source: rgb(0x74, 0xad, 0x78),
    picked: rgb(0x7a, 0xa2, 0xdc),
    target: rgb(0xd0, 0x8a, 0x5a),
    drop_hover: rgba(208, 138, 90, 60),
    swap: rgb(0xd9, 0x8a, 0x80),
    up: rgb(0x7f, 0xdc, 0x8a),
    down: rgb(0xff, 0x8a, 0x80),
    cost: rgb(0x2f, 0x6f, 0x3e),
    cost_ring: rgba(0xbe, 0xe6, 0xbe, 140),
    cost_text: rgb(0xff, 0xff, 0xff),
    cost_up: rgb(0x3e, 0x9a, 0x50),
    cost_up_ring: rgb(0xd7, 0xff, 0x8a),
    cost_up_text: rgb(0xea, 0xff, 0xb0),
    cost_down_ring: rgb(0xff, 0xc9, 0xa8),
    cost_down_text: rgb(0xff, 0xc9, 0xa8),
    keyword_back: rgba(0, 0, 0, 204),
    keyword_on_art: rgb(0xd2, 0xbd, 0x6e),
    toolbar: rgb(0x2b, 0x2b, 0x2b),
    dock: rgb(0x24, 0x24, 0x24),
    status_bar: rgb(0x23, 0x23, 0x23),
    tool_icon: rgb(0xc2, 0xc2, 0xc2),
    candidate: rgba(122, 162, 220, 30),
    bar_track: rgb(0x3a, 0x3a, 0x3a),
    menu_bar: rgb(0x26, 0x26, 0x26),
    menu_open: rgb(0x38, 0x38, 0x38),
    tab: rgb(0x1c, 0x1c, 0x1c),
    tab_hover: rgb(0x23, 0x23, 0x23),
    mark_hover: rgba(0xff, 0xff, 0xff, 31),
    opponent_move: rgb(0xa9, 0x9b, 0xc4),
    seat_first: rgba(0xd2, 0xa0, 0x50, 22),
    seat_second: rgba(0xb4, 0x8a, 0xd0, 26),
};

/// いまのテーマ。アプリに1つ置くグローバル状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CurrentTheme(Theme);

impl Global for CurrentTheme {}

/// 画面のテーマを変える。配色と gpui-component の部品の色を揃える。
pub fn set_theme(theme: Theme, cx: &mut App) {
    cx.set_global(CurrentTheme(theme));
    let mode = match theme {
        Theme::Light => ThemeMode::Light,
        Theme::Dark => ThemeMode::Dark,
    };
    ComponentTheme::change(mode, None, cx);
    // 表の部品は部品のテーマの色を使う。表の色だけを画面の配色に合わせ、ほかの部品の色は変えない。
    let palette = Palette::of(theme);
    ComponentTheme::update(cx, |theme| {
        theme.colors.table = palette.panel.into();
        theme.colors.table_even = palette.panel.into();
        theme.colors.table_head = palette.panel2.into();
        theme.colors.table_head_foreground = palette.muted.into();
        theme.colors.table_hover = palette.hover.into();
        theme.colors.table_active = palette.selected.into();
        theme.colors.table_active_border = palette.accent.into();
        theme.colors.table_row_border = palette.border.into();
    });
}

/// いまのテーマ。
pub fn theme(cx: &App) -> Theme {
    cx.global::<CurrentTheme>().0
}

/// いまの配色。
pub fn current(cx: &App) -> &'static Palette {
    Palette::of(cx.global::<CurrentTheme>().0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 見本の `tokens.css` の値（`0xrrggbb` と不透明度）。
    const fn hex(value: u32, a: u8) -> Rgba {
        rgba((value >> 16) as u8, (value >> 8) as u8, value as u8, a)
    }

    #[test]
    fn the_light_theme_has_the_values_of_the_mock() {
        let palette = &LIGHT;
        let fields: [(&str, Rgba, u32, u8); 58] = [
            ("background", palette.background, 0xececec, 255),
            ("side", palette.side, 0xe6e6e6, 255),
            ("panel", palette.panel, 0xffffff, 255),
            ("panel2", palette.panel2, 0xf4f4f4, 255),
            ("panel_active", palette.panel_active, 0xdde6f4, 255),
            ("border", palette.border, 0xc4c4c4, 255),
            ("border_none", palette.border_none, 0xc4c4c4, 0),
            ("text", palette.text, 0x1e1e1e, 255),
            ("muted", palette.muted, 0x6b6b6b, 255),
            ("header", palette.header, 0x1f4e9c, 255),
            ("accent", palette.accent, 0x1f4e9c, 255),
            ("notice", palette.notice, 0xa07c00, 255),
            ("error_background", palette.error_background, 0xfdecea, 255),
            ("error_line", palette.error_line, 0xe9b8b3, 255),
            ("life", palette.life, 0x2e7d32, 255),
            ("pp", palette.pp, 0x1f4e9c, 255),
            ("card_back", palette.card_back, 0x9aa6b8, 255),
            ("card_back_dark", palette.card_back_dark, 0x8c98ab, 255),
            ("placeholder", palette.placeholder, 0xe0e0e0, 255),
            ("overlay", palette.overlay, 0x000000, 96),
            ("dim", palette.dim, 0x000000, 148),
            ("evolved", palette.evolved, 0xa07c00, 255),
            ("evolved_strip", palette.evolved_strip, 0xecd98c, 255),
            ("super_evolved", palette.super_evolved, 0x7b3fa0, 255),
            ("super_strip", palette.super_strip, 0xd9c0ea, 255),
            ("selected", palette.selected, 0xdbe5f5, 255),
            ("hover", palette.hover, 0xeef2f8, 255),
            ("source", palette.source, 0x2e7d32, 255),
            ("picked", palette.picked, 0x1f4e9c, 255),
            ("target", palette.target, 0xc25a00, 255),
            ("drop_hover", palette.drop_hover, 0xc25a00, 50),
            ("swap", palette.swap, 0xb3261e, 255),
            ("up", palette.up, 0x2e7d32, 255),
            ("down", palette.down, 0xc62828, 255),
            ("cost", palette.cost, 0x2f6f3e, 255),
            ("cost_ring", palette.cost_ring, 0xbee6be, 140),
            ("cost_text", palette.cost_text, 0xffffff, 255),
            ("cost_up", palette.cost_up, 0x3e9a50, 255),
            ("cost_up_ring", palette.cost_up_ring, 0xd7ff8a, 255),
            ("cost_up_text", palette.cost_up_text, 0xeaffb0, 255),
            ("cost_down_ring", palette.cost_down_ring, 0xffc9a8, 255),
            ("cost_down_text", palette.cost_down_text, 0xffc9a8, 255),
            ("keyword_back", palette.keyword_back, 0x000000, 204),
            ("keyword_on_art", palette.keyword_on_art, 0xd2bd6e, 255),
            ("toolbar", palette.toolbar, 0xf2f2f2, 255),
            ("dock", palette.dock, 0xf2f2f2, 255),
            ("status_bar", palette.status_bar, 0xe2e2e2, 255),
            ("tool_icon", palette.tool_icon, 0x3c3c3c, 255),
            ("candidate", palette.candidate, 0x1f4e9c, 26),
            ("bar_track", palette.bar_track, 0xdcdcdc, 255),
            ("menu_bar", palette.menu_bar, 0xf6f6f6, 255),
            ("menu_open", palette.menu_open, 0xdde6f4, 255),
            ("tab", palette.tab, 0xebebeb, 255),
            ("tab_hover", palette.tab_hover, 0xf2f2f2, 255),
            ("mark_hover", palette.mark_hover, 0x000000, 23),
            ("opponent_move", palette.opponent_move, 0x7a4f8f, 255),
            ("seat_first", palette.seat_first, 0xc88200, 20),
            ("seat_second", palette.seat_second, 0x7b3fa0, 16),
        ];
        for (name, actual, value, alpha) in fields {
            let name = format!("{name} of the light theme");
            assert_eq!(actual, hex(value, alpha), "{name}");
        }
    }

    #[test]
    fn the_dark_theme_has_the_values_of_the_mock() {
        let palette = &DARK;
        let fields: [(&str, Rgba, u32, u8); 58] = [
            ("background", palette.background, 0x1f1f1f, 255),
            ("side", palette.side, 0x232323, 255),
            ("panel", palette.panel, 0x2a2a2a, 255),
            ("panel2", palette.panel2, 0x303030, 255),
            ("panel_active", palette.panel_active, 0x2f3540, 255),
            ("border", palette.border, 0x3d3d3d, 255),
            ("border_none", palette.border_none, 0x3d3d3d, 0),
            ("text", palette.text, 0xd4d4d4, 255),
            ("muted", palette.muted, 0x8f8f8f, 255),
            ("header", palette.header, 0x7aa2dc, 255),
            ("accent", palette.accent, 0x7aa2dc, 255),
            ("notice", palette.notice, 0xd2bd6e, 255),
            ("error_background", palette.error_background, 0x432b29, 255),
            ("error_line", palette.error_line, 0x6b423e, 255),
            ("life", palette.life, 0x74ad78, 255),
            ("pp", palette.pp, 0x7aa2dc, 255),
            ("card_back", palette.card_back, 0x4a5466, 255),
            ("card_back_dark", palette.card_back_dark, 0x424c5d, 255),
            ("placeholder", palette.placeholder, 0x2e2e2e, 255),
            ("overlay", palette.overlay, 0x000000, 170),
            ("dim", palette.dim, 0x000000, 148),
            ("evolved", palette.evolved, 0xd2bd6e, 255),
            ("evolved_strip", palette.evolved_strip, 0x5e4f1c, 255),
            ("super_evolved", palette.super_evolved, 0xb48ad0, 255),
            ("super_strip", palette.super_strip, 0x54396f, 255),
            ("selected", palette.selected, 0x2f3540, 255),
            ("hover", palette.hover, 0x303030, 255),
            ("source", palette.source, 0x74ad78, 255),
            ("picked", palette.picked, 0x7aa2dc, 255),
            ("target", palette.target, 0xd08a5a, 255),
            ("drop_hover", palette.drop_hover, 0xd08a5a, 60),
            ("swap", palette.swap, 0xd98a80, 255),
            ("up", palette.up, 0x7fdc8a, 255),
            ("down", palette.down, 0xff8a80, 255),
            ("cost", palette.cost, 0x2f6f3e, 255),
            ("cost_ring", palette.cost_ring, 0xbee6be, 140),
            ("cost_text", palette.cost_text, 0xffffff, 255),
            ("cost_up", palette.cost_up, 0x3e9a50, 255),
            ("cost_up_ring", palette.cost_up_ring, 0xd7ff8a, 255),
            ("cost_up_text", palette.cost_up_text, 0xeaffb0, 255),
            ("cost_down_ring", palette.cost_down_ring, 0xffc9a8, 255),
            ("cost_down_text", palette.cost_down_text, 0xffc9a8, 255),
            ("keyword_back", palette.keyword_back, 0x000000, 204),
            ("keyword_on_art", palette.keyword_on_art, 0xd2bd6e, 255),
            ("toolbar", palette.toolbar, 0x2b2b2b, 255),
            ("dock", palette.dock, 0x242424, 255),
            ("status_bar", palette.status_bar, 0x232323, 255),
            ("tool_icon", palette.tool_icon, 0xc2c2c2, 255),
            ("candidate", palette.candidate, 0x7aa2dc, 30),
            ("bar_track", palette.bar_track, 0x3a3a3a, 255),
            ("menu_bar", palette.menu_bar, 0x262626, 255),
            ("menu_open", palette.menu_open, 0x383838, 255),
            ("tab", palette.tab, 0x1c1c1c, 255),
            ("tab_hover", palette.tab_hover, 0x232323, 255),
            ("mark_hover", palette.mark_hover, 0xffffff, 31),
            ("opponent_move", palette.opponent_move, 0xa99bc4, 255),
            ("seat_first", palette.seat_first, 0xd2a050, 22),
            ("seat_second", palette.seat_second, 0xb48ad0, 26),
        ];
        for (name, actual, value, alpha) in fields {
            let name = format!("{name} of the dark theme");
            assert_eq!(actual, hex(value, alpha), "{name}");
        }
    }

    #[test]
    fn the_two_themes_have_different_colors() {
        assert_ne!(LIGHT.background, DARK.background);
        assert_ne!(LIGHT.text, DARK.text);
        assert_ne!(LIGHT.up, DARK.up);
        assert_ne!(LIGHT.evolved_strip, DARK.evolved_strip);
        assert_ne!(LIGHT.super_strip, DARK.super_strip);
    }
}
