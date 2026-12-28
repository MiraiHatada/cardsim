//! 画面の配色。テーマごとの値を持つ。
//!
//! 色は役割ごとに名前を付け、画面のコードは [`current`] が返す配色から取る。
//! 値は GitHub Primer の色の段（[`crate::primer`]）から選ぶ。
//! 同じ番号の段でもテーマで明るさが逆になるので、どの段を使うかはテーマごとに決める。
//! 段に無い色は作らない。変えてよいのは不透明度だけ。
//! 例外は部品のホバー・押下などの色で、役割の色の明度をずらして作る（[`component_colors`]）。

use crate::primer::{self, Scale};
use cardsim_app::{Class, Theme};
use gpui_kit::component::{Theme as ComponentTheme, ThemeColor, ThemeMode};
use gpui_kit::{App, Global, Hsla, Rgba};

const WHITE: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

/// 不透明度（0〜255）だけを変えた色。
const fn alpha(color: Rgba, a: u8) -> Rgba {
    Rgba {
        a: a as f32 / 255.0,
        ..color
    }
}

/// 絵や画面を暗くするために重ねる黒。
const fn black(a: u8) -> Rgba {
    Rgba {
        r: 0.0,
        g: 0.0,
        b: 0.0,
        a: a as f32 / 255.0,
    }
}

/// 画面の色。名前は使う場所ではなく意味を表す。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Rgba,
    pub side: Rgba,
    pub panel: Rgba,
    /// 段の地。
    pub panel2: Rgba,
    /// カードの地。盤面の地から浮かせる。
    pub card: Rgba,
    /// 状態の無いカードの枠と、デッキの山の縁。
    pub card_line: Rgba,
    pub panel_active: Rgba,
    pub border: Rgba,
    /// 入力欄・ドロップダウン・輪郭付きボタンの枠。区切り線より地との明暗差が大きい。
    pub field_border: Rgba,
    /// 枠を描かないときの `border`（不透明度0）。
    pub border_none: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    /// 見出しと項目名。
    pub header: Rgba,
    /// 手番、選んだ手、結果。
    pub accent: Rgba,
    /// 強調の青を地にしたときの文字色。
    pub on_accent: Rgba,
    /// 主ボタンの通常時、ホバー時、押下時の塗り。
    pub primary: Rgba,
    pub primary_hover: Rgba,
    pub primary_pressed: Rgba,
    /// 次に押す主ボタンを示す緑の枠。ボタンの塗りとも背景とも区別できる色。
    pub ready: Rgba,
    /// 選んだ項目の地。下に `accent` の短い線を添える。
    pub choice: Rgba,
    /// ボタンの控えめな枠。
    pub button_border: Rgba,
    /// 普通のボタンのホバー時と押下時の地。通常時は `panel2`。
    pub button_hover: Rgba,
    pub button_pressed: Rgba,
    /// 危険ボタンのホバー時と押下時の塗り。通常時の文字色は `down`。
    pub danger_hover: Rgba,
    pub danger_pressed: Rgba,
    /// ツールバーのボタンを押したときの地。
    pub tool_pressed: Rgba,
    /// 青や赤で塗ったボタンの文字色。
    pub on_fill: Rgba,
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
    /// 対戦画面：選んでいる途中の盤面を覆う幕。盤面を沈めるものなので、どのテーマでも暗い。
    pub veil: Rgba,
    /// 選んだ環境で使えないカードの絵に重ねる黒。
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
    /// 対戦画面：プレイできる手札とリーダーを攻撃できるカードの枠。
    pub source: Rgba,
    /// 対戦画面：別の形でプレイできる手札の枠。
    pub alt_form: Rgba,
    /// 対戦画面：フォロワーだけを攻撃できるカードと【アクト】できるカードの枠。
    pub limited: Rgba,
    /// 選択枠。行動の青・緑・黄や対象の橙と区別できる無彩色。
    pub picked: Rgba,
    /// 選んだカードの行の地。`picked` の不透明度を下げる。
    pub picked_row: Rgba,
    /// マリガンで戻すカードの絵に重ねる丸の背景色と矢印の色。
    pub pick_art: Rgba,
    pub on_pick_art: Rgba,
    /// 絵が無い札に使うクラスごとの色。
    pub classes: ClassColors,
    /// 対戦画面：行き先・選べる対象（点滅させる）。
    pub target: Rgba,
    /// 対戦画面：ドラッグ中に指している落とし先。
    pub drop_hover: Rgba,
    /// 対戦画面：有効化したエクストラPPの塗りと「+1」。
    pub armed: Rgba,
    /// 【アクト】と【融合】のボタンの背景色。警告に見えないように、枠より落ち着いた黄色を使う。
    pub extra: Rgba,
    /// 対戦画面：使ったエクストラPPの案内。`muted` より1段沈める。
    pub spent: Rgba,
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
    /// カードの絵に重ねる札の地と文字色。絵の明るさによらず読めるようにする。
    /// `keyword_on_art` は黄、`down_on_art` は赤。
    pub label_on_art: Rgba,
    pub keyword_on_art: Rgba,
    pub down_on_art: Rgba,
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
    /// タブの印の枠やメニューの行にマウスを乗せたときの地。
    pub mark_hover: Rgba,
    /// 対戦画面：読み筋の相手の手を示す色。体力の赤と系統を分ける。
    pub opponent_move: Rgba,
    /// 一覧で、先攻の列と後攻の列を見分ける薄い地。選んだ行の色が透けるように重ねる。
    pub seat_first: Rgba,
    pub seat_second: Rgba,
}

/// 選んだ行の地の不透明度（14%）。
const PICKED_ROW: u8 = 36;

/// クラスごとの色。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassColors {
    pub neutral: Rgba,
    pub forest: Rgba,
    pub sword: Rgba,
    pub rune: Rgba,
    pub dragon: Rgba,
    pub abyss: Rgba,
    pub haven: Rgba,
    pub portal: Rgba,
}

impl ClassColors {
    pub fn of(&self, class: Class) -> Rgba {
        match class {
            Class::Neutral => self.neutral,
            Class::Forest => self.forest,
            Class::Sword => self.sword,
            Class::Rune => self.rune,
            Class::Dragon => self.dragon,
            Class::Abyss => self.abyss,
            Class::Haven => self.haven,
            Class::Portal => self.portal,
        }
    }
}

/// 黄を使うロイヤルとビショップは、テーマごとに色の段を選ぶ。
const fn class_colors(c: &Scale, sword: Rgba, haven: Rgba) -> ClassColors {
    ClassColors {
        neutral: c.neutral[9],
        forest: c.green[4],
        sword,
        rune: c.blue[4],
        dragon: c.orange[4],
        abyss: c.pink[4],
        haven,
        portal: c.purple[4],
    }
}

impl Palette {
    /// テーマの配色。
    pub fn of(theme: Theme) -> &'static Palette {
        match theme {
            Theme::GitHubDark => &DARK,
            Theme::GitHubDarkDimmed => &DARK_DIMMED,
            Theme::GitHubLight => &LIGHT,
        }
    }
}

/// 暗いテーマごとに選ぶ色。
struct Surfaces {
    side: Rgba,
    background: Rgba,
    panel: Rgba,
    panel2: Rgba,
    button_border: Rgba,
    menu_open: Rgba,
    card_back: Rgba,
    card_back_dark: Rgba,
    text: Rgba,
    accent: Rgba,
    opponent_move: Rgba,
    evolved_strip: Rgba,
    super_strip: Rgba,
}

/// 暗いテーマで共通の色の割り当て。
const fn dark(c: &Scale, s: &Surfaces) -> Palette {
    Palette {
        background: s.background,
        side: s.side,
        panel: s.panel,
        panel2: s.panel2,
        card: s.panel2,
        card_line: c.neutral[7],
        panel_active: alpha(c.neutral[8], 51),
        border: c.neutral[7],
        field_border: c.neutral[8],
        border_none: alpha(c.neutral[7], 0),
        text: s.text,
        muted: c.neutral[9],
        header: s.text,
        accent: s.accent,
        on_accent: c.neutral[0],
        primary: c.blue[5],
        primary_hover: c.blue[6],
        primary_pressed: c.blue[7],
        ready: c.green[2],
        choice: c.blue[8],
        button_border: s.button_border,
        button_hover: c.neutral[6],
        button_pressed: c.neutral[7],
        danger_hover: c.red[6],
        danger_pressed: c.red[7],
        tool_pressed: alpha(c.neutral[8], 102),
        on_fill: WHITE,
        notice: c.yellow[3],
        error_background: alpha(c.red[4], 38),
        error_line: alpha(c.red[4], 102),
        life: c.green[3],
        pp: s.accent,
        card_back: s.card_back,
        card_back_dark: s.card_back_dark,
        placeholder: s.panel2,
        overlay: black(170),
        veil: primer::DARK.neutral[0],
        dim: black(148),
        evolved: c.yellow[3],
        evolved_strip: s.evolved_strip,
        super_evolved: c.purple[4],
        super_strip: s.super_strip,
        selected: alpha(c.blue[4], 38),
        hover: alpha(c.neutral[8], 51),
        source: c.green[3],
        alt_form: c.blue[3],
        limited: c.yellow[2],
        picked: c.neutral[10],
        picked_row: alpha(c.neutral[10], PICKED_ROW),
        pick_art: c.neutral[10],
        on_pick_art: c.neutral[0],
        classes: class_colors(c, c.yellow[3], c.yellow[0]),
        target: c.orange[4],
        drop_hover: alpha(c.orange[4], 60),
        armed: c.orange[3],
        extra: c.yellow[5],
        spent: c.neutral[8],
        up: c.green[3],
        down: c.red[3],
        cost: c.green[6],
        cost_ring: alpha(c.green[1], 140),
        cost_text: WHITE,
        cost_up: c.green[5],
        cost_up_ring: c.green[1],
        cost_up_text: WHITE,
        cost_down_ring: c.orange[0],
        cost_down_text: c.orange[0],
        label_on_art: black(210),
        keyword_on_art: c.yellow[3],
        down_on_art: c.red[3],
        toolbar: s.panel,
        dock: s.background,
        status_bar: s.side,
        tool_icon: s.text,
        candidate: alpha(c.blue[4], 38),
        bar_track: c.neutral[7],
        menu_bar: s.side,
        menu_open: s.menu_open,
        tab: s.side,
        tab_hover: s.background,
        mark_hover: alpha(c.neutral[8], 64),
        opponent_move: s.opponent_move,
        seat_first: alpha(c.yellow[3], 20),
        seat_second: alpha(c.purple[4], 24),
    }
}

/// GitHub Dark の配色。
pub const DARK: Palette = {
    let c = &primer::DARK;
    dark(
        c,
        &Surfaces {
            side: c.neutral[0],
            background: c.neutral[1],
            panel: c.neutral[2],
            panel2: c.neutral[3],
            button_border: c.neutral[7],
            menu_open: c.neutral[4],
            card_back: c.neutral[6],
            card_back_dark: c.neutral[4],
            text: c.neutral[12],
            accent: c.accent,
            opponent_move: c.pink[4],
            evolved_strip: c.yellow[7],
            super_strip: c.purple[7],
        },
    )
};

/// GitHub Dark Dimmed の配色。面が明るい分、字に使う青と桃は明るくする。
/// 進化と超進化の帯は1段暗くし、数字との明暗差を保つ。
pub const DARK_DIMMED: Palette = {
    let c = &primer::DARK_DIMMED;
    dark(
        c,
        &Surfaces {
            side: c.neutral[2],
            background: c.neutral[3],
            panel: c.neutral[4],
            panel2: c.neutral[5],
            // 背景色の明暗差が小さいので、Darkよりボタンの枠を明るくする。
            button_border: alpha(c.neutral[8], 178),
            menu_open: c.neutral[6],
            card_back: c.neutral[7],
            card_back_dark: c.neutral[6],
            text: c.neutral[11],
            accent: c.blue[3],
            opponent_move: c.pink[3],
            evolved_strip: c.yellow[8],
            super_strip: c.purple[8],
        },
    )
};

/// GitHub Light の配色。
pub const LIGHT: Palette = {
    let c = &primer::LIGHT;
    Palette {
        background: c.neutral[0],
        side: c.neutral[2],
        panel: c.neutral[1],
        panel2: c.neutral[2],
        card: c.neutral[0],
        card_line: c.neutral[8],
        panel_active: alpha(c.neutral[8], 51),
        border: c.neutral[6],
        field_border: c.neutral[8],
        border_none: alpha(c.neutral[6], 0),
        text: c.neutral[13],
        muted: c.neutral[9],
        header: c.neutral[13],
        accent: c.accent,
        on_accent: WHITE,
        primary: c.blue[5],
        primary_hover: c.blue[6],
        primary_pressed: c.blue[7],
        ready: c.green[3],
        choice: c.blue[0],
        button_border: c.neutral[6],
        button_hover: c.neutral[4],
        button_pressed: c.neutral[6],
        danger_hover: c.red[6],
        danger_pressed: c.red[7],
        tool_pressed: alpha(c.neutral[8], 102),
        on_fill: WHITE,
        notice: c.yellow[6],
        error_background: c.red[0],
        error_line: c.red[1],
        life: c.green[5],
        pp: c.accent,
        card_back: alpha(c.neutral[8], 90),
        card_back_dark: c.neutral[7],
        placeholder: c.neutral[2],
        overlay: black(96),
        veil: primer::DARK.neutral[0],
        dim: black(148),
        evolved: c.yellow[4],
        evolved_strip: c.yellow[1],
        super_evolved: c.purple[5],
        super_strip: c.purple[1],
        selected: alpha(c.blue[4], 38),
        hover: alpha(c.neutral[8], 51),
        source: c.green[5],
        alt_form: c.blue[5],
        limited: c.yellow[4],
        // カードの濃い枠の隣でも見分けられる段。
        picked: c.neutral[12],
        picked_row: alpha(c.neutral[10], PICKED_ROW),
        // `picked` は黒に近く、暗くした絵の上で見えにくいので、丸には明るい灰色を使う。
        pick_art: c.neutral[6],
        on_pick_art: c.neutral[13],
        classes: class_colors(c, c.yellow[4], c.yellow[2]),
        target: c.orange[5],
        drop_hover: alpha(c.orange[5], 50),
        armed: c.orange[5],
        extra: c.yellow[5],
        spent: c.neutral[8],
        up: c.green[5],
        down: c.red[5],
        cost: c.green[6],
        cost_ring: alpha(c.green[1], 140),
        cost_text: WHITE,
        cost_up: c.green[5],
        cost_up_ring: c.green[1],
        cost_up_text: c.green[0],
        cost_down_ring: c.orange[1],
        cost_down_text: c.orange[1],
        label_on_art: black(210),
        keyword_on_art: c.yellow[2],
        down_on_art: c.red[3],
        toolbar: c.neutral[1],
        dock: c.neutral[0],
        status_bar: c.neutral[2],
        tool_icon: c.neutral[13],
        candidate: alpha(c.blue[4], 38),
        bar_track: c.neutral[5],
        menu_bar: c.neutral[2],
        menu_open: c.neutral[4],
        tab: c.neutral[2],
        tab_hover: c.neutral[1],
        mark_hover: alpha(c.neutral[8], 64),
        opponent_move: c.pink[6],
        seat_first: alpha(c.yellow[4], 28),
        seat_second: alpha(c.purple[4], 24),
    }
};

/// いまのテーマ。アプリに1つ置くグローバル状態。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CurrentTheme(Theme);

impl Global for CurrentTheme {}

/// 部品の色を全部 `Palette` から作る。
///
/// `ThemeColor` は外の crate から全フィールドを列挙して初期化できない。
/// 元の値 `base` を替えて結果を比べると、代入し忘れたフィールドをテストで検出できる。
fn component_colors(base: ThemeColor, theme: Theme, palette: &Palette) -> ThemeColor {
    let dark = theme.is_dark();
    let panel: Hsla = palette.panel.into();
    let panel2: Hsla = palette.panel2.into();
    let border: Hsla = palette.border.into();
    let field_border: Hsla = palette.field_border.into();
    let text: Hsla = palette.text.into();
    let muted: Hsla = palette.muted.into();
    let accent: Hsla = palette.accent.into();
    let on_accent: Hsla = palette.on_accent.into();
    let hover: Hsla = palette.hover.into();
    let mark_hover: Hsla = palette.mark_hover.into();
    let selected: Hsla = palette.selected.into();
    let down: Hsla = palette.down.into();
    let up: Hsla = palette.up.into();
    let notice: Hsla = palette.notice.into();
    let side: Hsla = palette.side.into();
    let tab: Hsla = palette.tab.into();
    let toolbar: Hsla = palette.toolbar.into();
    let menu_bar: Hsla = palette.menu_bar.into();
    let status_bar: Hsla = palette.status_bar.into();
    let overlay: Hsla = palette.overlay.into();
    let drop_hover: Hsla = palette.drop_hover.into();
    let border_none: Hsla = palette.border_none.into();
    let life: Hsla = palette.life.into();
    let super_evolved: Hsla = palette.super_evolved.into();
    let opponent_move: Hsla = palette.opponent_move.into();
    let pp: Hsla = palette.pp.into();
    let hover_panel2 = hover_of(panel2, dark);
    let active_panel2 = active_of(panel2, dark);
    let hover_accent = hover_of(accent, dark);
    let active_accent = active_of(accent, dark);
    let hover_down = hover_of(down, dark);
    let active_down = active_of(down, dark);
    let hover_up = hover_of(up, dark);
    let active_up = active_of(up, dark);
    let hover_notice = hover_of(notice, dark);
    let active_notice = active_of(notice, dark);
    let scrollbar_thumb = muted.opacity(0.6);
    let selection = accent.opacity(0.35);

    let mut colors = base;
    // 部品の `accent` は強調の青ではなくホバー時の地。暗では `hover` と `panel` の差が小さいため `mark_hover` を使う。
    colors.accent = mark_hover;
    colors.accent_foreground = text;
    colors.accordion = panel;
    colors.background = panel;
    colors.border = border;
    colors.button = panel2;
    colors.button_active = active_panel2;
    colors.button_foreground = text;
    colors.button_hover = hover_panel2;
    colors.button_danger = down;
    colors.button_danger_active = active_down;
    colors.button_danger_foreground = on_accent;
    colors.button_danger_hover = hover_down;
    colors.button_info = accent;
    colors.button_info_active = active_accent;
    colors.button_info_foreground = on_accent;
    colors.button_info_hover = hover_accent;
    colors.button_primary = palette.primary.into();
    colors.button_primary_active = palette.primary_pressed.into();
    colors.button_primary_foreground = palette.on_fill.into();
    colors.button_primary_hover = palette.primary_hover.into();
    colors.button_secondary = panel2;
    colors.button_secondary_active = active_panel2;
    colors.button_secondary_foreground = text;
    colors.button_secondary_hover = hover_panel2;
    colors.button_success = up;
    colors.button_success_active = active_up;
    colors.button_success_foreground = on_accent;
    colors.button_success_hover = hover_up;
    colors.button_warning = notice;
    colors.button_warning_active = active_notice;
    colors.button_warning_foreground = on_accent;
    colors.button_warning_hover = hover_notice;
    colors.group_box = panel;
    colors.group_box_foreground = text;
    colors.caret = accent;
    colors.chart_1 = accent;
    colors.chart_2 = life;
    colors.chart_3 = notice;
    colors.chart_4 = super_evolved;
    colors.chart_5 = opponent_move;
    colors.chart_bullish = up;
    colors.chart_bearish = down;
    colors.chart_grid = border;
    colors.danger = down;
    colors.danger_active = active_down;
    colors.danger_foreground = on_accent;
    colors.danger_hover = hover_down;
    colors.description_list_label = panel2;
    colors.description_list_label_foreground = muted;
    colors.drag_border = accent;
    colors.drop_target = drop_hover;
    colors.foreground = text;
    colors.info = accent;
    colors.info_active = active_accent;
    colors.info_foreground = on_accent;
    colors.info_hover = hover_accent;
    colors.input = field_border;
    colors.link = accent;
    colors.link_active = active_accent;
    colors.link_hover = hover_accent;
    colors.list = panel;
    colors.list_active = selected;
    colors.list_active_border = accent;
    colors.list_even = panel;
    colors.list_head = panel2;
    colors.list_hover = hover;
    colors.list_highlight_foreground = accent;
    colors.muted = panel2;
    colors.muted_foreground = muted;
    colors.popover = panel;
    colors.popover_foreground = text;
    colors.primary = accent;
    colors.primary_active = active_accent;
    colors.primary_foreground = on_accent;
    colors.primary_hover = hover_accent;
    colors.progress_bar = accent;
    colors.ring = accent;
    colors.scrollbar = border_none;
    colors.scrollbar_thumb = scrollbar_thumb;
    colors.scrollbar_thumb_hover = hover_of(scrollbar_thumb, dark);
    colors.secondary = panel2;
    colors.secondary_active = active_panel2;
    colors.secondary_foreground = text;
    colors.secondary_hover = hover_panel2;
    colors.selection = selection;
    colors.sidebar = side;
    colors.sidebar_accent = hover;
    colors.sidebar_accent_foreground = text;
    colors.sidebar_border = border;
    colors.sidebar_foreground = text;
    colors.sidebar_primary = accent;
    colors.sidebar_primary_foreground = on_accent;
    colors.skeleton = panel2;
    colors.slider_bar = accent;
    colors.slider_thumb = panel;
    colors.success = up;
    colors.success_foreground = on_accent;
    colors.success_hover = hover_up;
    colors.success_active = active_up;
    colors.switch = border;
    colors.switch_thumb = panel;
    colors.tab = tab;
    colors.tab_active = toolbar;
    colors.tab_active_foreground = text;
    colors.tab_bar = tab;
    colors.tab_bar_segmented = panel2;
    colors.tab_foreground = muted;
    colors.table = panel;
    colors.table_active = selected;
    colors.table_active_border = accent;
    colors.table_even = panel;
    colors.table_head = panel2;
    colors.table_head_foreground = muted;
    colors.table_foot = panel2;
    colors.table_foot_foreground = muted;
    colors.table_hover = hover;
    colors.table_row_border = border;
    colors.title_bar = menu_bar;
    colors.title_bar_border = border;
    colors.status_bar = status_bar;
    colors.status_bar_border = border;
    colors.warning = notice;
    colors.warning_active = active_notice;
    colors.warning_hover = hover_notice;
    colors.warning_foreground = on_accent;
    colors.overlay = overlay;
    colors.window_border = border;
    colors.red = down;
    colors.red_light = lighter(down);
    colors.green = up;
    colors.green_light = lighter(up);
    colors.blue = accent;
    colors.blue_light = lighter(accent);
    colors.yellow = notice;
    colors.yellow_light = lighter(notice);
    colors.magenta = super_evolved;
    colors.magenta_light = lighter(super_evolved);
    colors.cyan = pp;
    colors.cyan_light = lighter(pp);
    colors
}

/// HSLの明度を暗では上げ、明では下げる。変化量は `amount`。
fn shift(color: Hsla, dark: bool, amount: f32) -> Hsla {
    let l = if dark {
        (color.l + amount).min(1.0)
    } else {
        (color.l - amount).max(0.0)
    };
    Hsla { l, ..color }
}

/// マウスを乗せたときの地。
fn hover_of(color: Hsla, dark: bool) -> Hsla {
    shift(color, dark, 0.08)
}

/// 押している間の地。
fn active_of(color: Hsla, dark: bool) -> Hsla {
    shift(color, dark, 0.16)
}

/// 色名が `_light` で終わるフィールドに使う明るい色。
fn lighter(color: Hsla) -> Hsla {
    Hsla {
        l: (color.l + 0.12).min(1.0),
        ..color
    }
}

/// 画面のテーマを変える。配色と gpui-component の部品の色を揃える。
pub fn set_theme(theme: Theme, cx: &mut App) {
    cx.set_global(CurrentTheme(theme));
    let mode = if theme.is_dark() {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    ComponentTheme::change(mode, None, cx);
    let palette = Palette::of(theme);
    let colors = component_colors(ThemeColor::default(), theme, palette);
    ComponentTheme::update(cx, |component| {
        component.colors = colors;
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

    /// 不透明な地 `below` に `color` を重ねた色。
    fn over(color: Rgba, below: Rgba) -> Rgba {
        below.blend(color)
    }

    /// WCAGのコントラスト比。どちらも不透明な色で渡す。
    fn contrast(a: Rgba, b: Rgba) -> f32 {
        fn luminance(color: Rgba) -> f32 {
            let linear = |channel: f32| {
                if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
        }
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// 目安に届かない字と地の組。
    ///
    /// 画面の配置を変えても使えるように、色の役割の組で確かめる。
    fn unreadable(palette: &Palette) -> Vec<String> {
        // ふつうの字は4.5、大きい字（太字なら18.67px以上）と、字でない枠や印は3（WCAG 2.1、レベルAA）。
        const TEXT: f32 = 4.5;
        const LARGE: f32 = 3.0;
        let p = palette;
        let mut pairs: Vec<(&str, Rgba, Rgba, f32)> = Vec::new();
        for (name, below) in [
            ("muted on background", p.background),
            ("muted on side", p.side),
            ("muted on panel", p.panel),
            ("muted on panel2", p.panel2),
            ("muted on card", p.card),
        ] {
            pairs.push((name, p.muted, below, TEXT));
            pairs.push(("text", p.text, below, TEXT));
            pairs.push(("text on hover", p.text, over(p.hover, below), TEXT));
            pairs.push(("text on selected", p.text, over(p.selected, below), TEXT));
        }
        // ハイライトしたメニュー項目の背景色。ショートカットの文字色は `muted`。
        let row = over(p.mark_hover, p.panel);
        pairs.push(("text on a menu row", p.text, row, TEXT));
        pairs.push(("muted on a menu row", p.muted, row, TEXT));
        for below in [p.background, p.side, p.panel] {
            pairs.push(("accent", p.accent, below, TEXT));
            pairs.push(("notice", p.notice, below, TEXT));
            pairs.push(("opponent_move", p.opponent_move, below, TEXT));
        }
        // 手札の攻撃力・体力は18pxの太字で、大きい字に入らない。
        for below in [p.background, p.side, p.panel, p.panel2, p.card] {
            pairs.push(("up", p.up, below, TEXT));
            pairs.push(("down", p.down, below, TEXT));
        }
        for seat in [p.seat_first, p.seat_second] {
            pairs.push(("text on a seat", p.text, over(seat, p.panel), TEXT));
        }
        let error = over(p.error_background, p.panel);
        pairs.push(("text on an error", p.text, error, TEXT));
        pairs.push(("on_accent", p.on_accent, p.accent, TEXT));
        for fill in [
            p.primary,
            p.primary_hover,
            p.primary_pressed,
            p.danger_hover,
            p.danger_pressed,
        ] {
            pairs.push(("on_fill", p.on_fill, fill, TEXT));
        }
        pairs.push(("text on a choice", p.text, p.choice, TEXT));
        pairs.push(("accent on a choice", p.accent, p.choice, LARGE));
        // 枠の色をボタンの塗りか背景に近づけると、近づけた側とのコントラスト比が下がる。
        // Lightの通常時は、塗りと背景の両方に対して確保できる比の上限が2.28。
        for below in [p.primary, p.primary_hover, p.primary_pressed, p.background] {
            pairs.push(("ready", p.ready, below, 2.25));
        }
        for (name, below) in [
            ("button_border on background", p.background),
            ("button_border on panel", p.panel),
        ] {
            pairs.push((name, over(p.button_border, below), below, LARGE));
        }
        for ground in [p.button_hover, p.button_pressed] {
            pairs.push(("text on a button", p.text, ground, TEXT));
        }
        pairs.push(("cost_text", p.cost_text, p.cost, TEXT));
        pairs.push(("cost_down_text", p.cost_down_text, p.cost, TEXT));
        pairs.push(("cost_up_text", p.cost_up_text, p.cost_up, TEXT));
        // 絵に重ねる札は、絵が真っ白でも読めること。
        let on_art = over(p.label_on_art, WHITE);
        pairs.push(("keyword_on_art", p.keyword_on_art, on_art, TEXT));
        pairs.push(("down_on_art", p.down_on_art, on_art, TEXT));
        // 進化の帯が付くのは場のカードだけで、攻撃力・体力は20pxの太字。
        for strip in [p.evolved_strip, p.super_strip] {
            pairs.push(("text on a strip", p.text, strip, TEXT));
            pairs.push(("up on a strip", p.up, strip, LARGE));
            pairs.push(("down on a strip", p.down, strip, LARGE));
        }
        for (name, frame) in [
            ("source", p.source),
            ("alt_form", p.alt_form),
            ("limited", p.limited),
            ("picked", p.picked),
            ("target", p.target),
            ("super_evolved", p.super_evolved),
            ("evolved", p.evolved),
        ] {
            pairs.push((name, frame, p.background, LARGE));
        }
        pairs.push(("picked on card", p.picked, p.card, LARGE));
        pairs.push(("on_pick_art on pick_art", p.on_pick_art, p.pick_art, TEXT));
        pairs.push(("picked beside card_line", p.picked, p.card_line, LARGE));
        for below in [p.background, p.side, p.panel] {
            let row = over(p.picked_row, below);
            pairs.push(("text on a picked row", p.text, row, TEXT));
        }
        pairs.push(("field_border on panel", p.field_border, p.panel, LARGE));
        pairs
            .into_iter()
            .map(|(name, color, below, floor)| (name, contrast(color, below), floor))
            .filter(|(_, ratio, floor)| ratio < floor)
            .map(|(name, ratio, floor)| format!("{name}: {ratio:.3} < {floor}"))
            .collect()
    }

    /// 普段の目視確認は既定のテーマが中心なので、全テーマのコントラスト比を確かめる。
    #[test]
    fn every_theme_keeps_its_text_and_marks_readable() {
        // Primer が同じ役割に使う段のまま受け入れた、目安に届かない組。
        // ボタンは枠を控えめにし、字と地の色で見分ける。枠のコントラスト比が変われば検出する。
        let accepted: [(Theme, &[&str]); 3] = [
            (
                Theme::GitHubDark,
                &[
                    "button_border on background: 1.922 < 3",
                    "button_border on panel: 1.758 < 3",
                ],
            ),
            (
                Theme::GitHubDarkDimmed,
                &[
                    "muted on panel2: 4.498 < 4.5",
                    "muted on card: 4.498 < 4.5",
                    "muted on a menu row: 3.811 < 4.5",
                    "button_border on background: 2.052 < 3",
                    "button_border on panel: 1.976 < 3",
                    "field_border on panel: 2.647 < 3",
                ],
            ),
            (
                Theme::GitHubLight,
                &[
                    "muted on a menu row: 4.465 < 4.5",
                    "button_border on background: 1.427 < 3",
                    "button_border on panel: 1.341 < 3",
                ],
            ),
        ];
        assert_eq!(accepted.map(|(theme, _)| theme), Theme::ALL);
        for (theme, accepted) in accepted {
            assert_eq!(unreadable(Palette::of(theme)), accepted, "{}", theme.name());
        }
    }

    /// 暗いテーマと同じ段番号を明るいテーマの赤に使うと、コントラスト不足を検出する。
    #[test]
    fn a_step_of_another_theme_is_found_unreadable() {
        let palette = Palette {
            down: primer::LIGHT.red[3],
            ..LIGHT
        };
        let failures = unreadable(&palette);
        assert!(
            failures.iter().any(|failure| failure.starts_with("down:")),
            "{failures:?}"
        );
    }

    /// 裏の札は、枠と縞が地に紛れず、盤面からも浮く。
    #[test]
    fn a_face_down_card_stands_out_in_every_theme() {
        for theme in Theme::ALL {
            let p = Palette::of(theme);
            let stripe = over(p.card_back, p.card_back_dark);
            for (name, a, b) in [
                ("line on back", p.card_line, p.card_back_dark),
                ("stripe on back", stripe, p.card_back_dark),
                ("line on panel", p.card_line, p.panel),
            ] {
                let ratio = contrast(a, b);
                assert!(ratio >= 1.15, "{} {name}: {ratio:.3}", theme.name());
            }
        }
    }

    #[test]
    fn the_themes_have_different_colors() {
        assert_ne!(DARK, DARK_DIMMED);
        assert_ne!(DARK, LIGHT);
        assert_ne!(DARK_DIMMED, LIGHT);
    }

    /// `Debug` の出力をフィールド名と値の組に分ける。色でないフィールドが増えたら、読み飛ばさずに落ちる。
    fn debug_fields(colors: &ThemeColor) -> Vec<(String, String)> {
        let text = format!("{colors:#?}");
        let body = text
            .strip_prefix("ThemeColor {\n")
            .and_then(|rest| rest.strip_suffix("\n}"))
            .expect("the debug form of a struct");
        let mut lines = body.lines();
        let mut fields = Vec::new();
        while let Some(line) = lines.next() {
            let name = line
                .trim()
                .strip_suffix(": Hsla {")
                .unwrap_or_else(|| panic!("{line:?} does not start a color"));
            let value: Vec<&str> = lines
                .by_ref()
                .map(str::trim)
                .take_while(|line| *line != "},")
                .collect();
            fields.push((name.to_string(), value.join(" ")));
        }
        fields
    }

    /// 色が同じことを確かめ、違えばフィールドの名前と値を出す。
    fn assert_same_colors(expected: &ThemeColor, actual: &ThemeColor, context: &str) {
        let differences: Vec<String> = debug_fields(expected)
            .into_iter()
            .zip(debug_fields(actual))
            .filter(|(expected, actual)| expected != actual)
            .map(|((name, expected), (_, actual))| format!("{name}: {expected} -> {actual}"))
            .collect();
        assert!(
            expected == actual,
            "{context} differs:\n{}",
            differences.join("\n")
        );
    }

    /// 各フィールドの値がすべて一致しないようにした比較用のテーマ色。
    fn bases() -> [(&'static str, ThemeColor); 3] {
        let mut light = *ThemeColor::light();
        // 部品の既定では `tab` だけが3つとも同じ透明色なので、明の値を替える。
        light.tab = LIGHT.accent.into();
        [
            ("default", ThemeColor::default()),
            ("light", light),
            ("dark", *ThemeColor::dark()),
        ]
    }

    /// 元の値がすべて一致するフィールドでは、結果を比べても代入漏れを検出できない。
    #[test]
    fn every_component_color_field_differs_between_the_bases() {
        let [default, light, dark] = bases().map(|(_, base)| debug_fields(&base));
        let same: Vec<&String> = default
            .iter()
            .filter(|field| light.contains(field) && dark.contains(field))
            .map(|(name, _)| name)
            .collect();
        assert!(same.is_empty(), "the bases agree on {same:?}");
    }

    /// どのテーマでもメニューの地とホバー時の行の色に差があることを確かめる。
    #[test]
    fn a_hovered_menu_row_stands_out_from_the_menu() {
        for theme in Theme::ALL {
            let colors = component_colors(ThemeColor::default(), theme, Palette::of(theme));
            let menu = Rgba::from(colors.popover);
            let row = menu.blend(Rgba::from(colors.accent));
            let difference = (row.g - menu.g).abs() * 255.;
            assert!(difference >= 16., "{theme:?} differs by {difference}");
        }
    }

    #[test]
    fn the_component_colors_do_not_depend_on_the_base() {
        for theme in Theme::ALL {
            let palette = Palette::of(theme);
            let expected = component_colors(ThemeColor::default(), theme, palette);
            for (name, base) in bases() {
                let actual = component_colors(base, theme, palette);
                assert_same_colors(
                    &expected,
                    &actual,
                    &format!("{theme:?} with the {name} base"),
                );
            }
        }
    }

    #[gpui_kit::test]
    fn set_theme_replaces_the_component_colors_and_their_tokens(cx: &mut gpui_kit::TestAppContext) {
        cx.update(gpui_kit::init);
        for theme in [
            Theme::GitHubLight,
            Theme::GitHubDarkDimmed,
            Theme::GitHubDark,
        ] {
            cx.update(|cx| set_theme(theme, cx));
            let palette = Palette::of(theme);
            let expected = component_colors(ThemeColor::default(), theme, palette);
            let (colors, tokens) = cx.update(|cx| {
                let current = ComponentTheme::global(cx);
                (current.colors, current.tokens)
            });
            assert_same_colors(&expected, &colors, &format!("{theme:?} after set_theme"));
            assert_eq!(
                tokens,
                gpui_kit::component::ThemeTokens::from(expected),
                "{theme:?} after set_theme has different tokens"
            );
        }
    }
}
