//! 画面の間で共有する状態。
//!
//! 途中で変わるものは `Entity` で持つ。
//! gpui は `Entity` を読むだけでは描き直さないので、使う画面が `cx.observe` で見張り、自分の表示データを作り直す。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use cardsim_app::{Cards, Labels, NewGame, ScreenName, Settings, Theme};
use cardsim_gui_parts::{art::ArtStore, palette};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity};

use crate::record_name::{self, RecordNames};
use crate::request::{self, Requests};

/// どの画面も使うもの。画面は作られるときに受け取る。
#[derive(Clone)]
pub struct Shared {
    /// 最新の環境のカードデータ。過去の環境の記録を開いた画面は、その記録に合わせたものを別に持つ。
    pub cards: Arc<Cards>,
    /// 利用者のDB。
    pub user_db: PathBuf,
    /// 画面の文言の言語。起動の間は変わらない。
    pub labels: Labels,
    /// カードの絵。
    pub art: Entity<ArtStore>,
    /// 設定。テーマが替わると知らせる。
    pub settings: Entity<SettingsStore>,
    /// 前にある画面。
    pub front: Entity<Front>,
    /// 画面から別の画面への頼み。枠が見張り、宛先へ渡す。
    pub requests: Entity<Requests>,
    /// 記録の名前が変わったことの知らせ。受けたい画面が見張る。
    pub record_names: Entity<RecordNames>,
}

impl Shared {
    /// `images_dir` が `None` なら絵を使わず、カードの名前を出す。
    pub fn new(
        cards: Arc<Cards>,
        user_db: PathBuf,
        images_dir: Option<PathBuf>,
        settings: SettingsStore,
        cx: &mut App,
    ) -> Self {
        palette::set_theme(settings.theme(), cx);
        Self {
            cards,
            user_db,
            labels: Labels::new(settings.current.lang),
            art: cx.new(|_| ArtStore::new(images_dir)),
            settings: cx.new(|_| settings),
            front: cx.new(|_| Front {
                screen: ScreenName::Home,
            }),
            requests: request::new(cx),
            record_names: record_name::new(cx),
        }
    }
}

/// 前にある画面。後ろの画面は、人を待つ仕事を新しく始めない。
pub struct Front {
    pub(crate) screen: ScreenName,
}

impl Front {
    pub fn screen(&self) -> ScreenName {
        self.screen
    }
}

/// 設定。保存した値と、起動の引数を重ねた今の値を分けて持つ。
#[derive(Default)]
pub struct SettingsStore {
    saved: Settings,
    current: Settings,
    path: Option<PathBuf>,
}

impl SettingsStore {
    /// `saved` はファイルから読んだ値、`current` は起動の引数を重ねた値。`path` が `None` なら保存しない。
    pub fn new(saved: Settings, current: Settings, path: Option<PathBuf>) -> Self {
        Self {
            saved,
            current,
            path,
        }
    }

    pub fn theme(&self) -> Theme {
        self.current.theme
    }

    /// 列の幅。列の安定した名前から幅へ。
    ///
    /// 名前の一覧を知っているのは画面なので、知らない名前と当てられない幅は呼んだ側が捨てる。
    pub fn column_widths(&self) -> &BTreeMap<String, f32> {
        &self.current.record_columns
    }

    /// 列の幅をまとめて置き換え、設定のファイルに保存する。
    ///
    /// 置き場が無ければ値を覚えるだけで書かない。
    /// 保存できなくても、覚えた値はそのまま使う。
    pub fn set_column_widths(
        &mut self,
        widths: BTreeMap<String, f32>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.current.record_columns = widths.clone();
        self.saved.record_columns = widths;
        cx.notify();
        self.save()
    }

    /// 記録の画面の絞り込みの欄を開いておくか。
    pub fn record_filter_open(&self) -> bool {
        self.current.record_filter_open
    }

    /// 絞り込みの欄を開くか畳むかを覚え、設定のファイルに保存する。
    ///
    /// 置き場が無ければ値を覚えるだけで書かない。
    /// 保存できなくても、覚えた値はそのまま使う。
    pub fn set_record_filter_open(
        &mut self,
        open: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.current.record_filter_open = open;
        self.saved.record_filter_open = open;
        cx.notify();
        self.save()
    }

    /// 次の対局の始め方。
    pub fn new_game(&self) -> &NewGame {
        &self.current.new_game
    }

    /// 対局の始め方を覚え、設定のファイルに保存する。
    ///
    /// 保存先の指定が無ければメモリ上の値だけを更新する。
    /// 保存できなくても、覚えた値はそのまま使う。
    pub fn set_new_game(
        &mut self,
        new_game: NewGame,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.current.new_game = new_game;
        self.saved.new_game = new_game;
        cx.notify();
        self.save()
    }

    /// 覚えている値を設定のファイルに書く。置き場が無ければ書かない。
    fn save(&self) -> Result<(), String> {
        match &self.path {
            Some(path) => self.saved.save(path),
            None => Ok(()),
        }
    }

    /// テーマを選び、設定のファイルに保存する。
    ///
    /// 起動の引数で重ねた言語は保存しない。
    /// 表示中のテーマと同じでも、選ばれたら保存する。
    pub(crate) fn choose_theme(
        &mut self,
        theme: Theme,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        self.current.theme = theme;
        self.saved.theme = theme;
        palette::set_theme(theme, cx);
        cx.notify();
        match &self.path {
            Some(path) => self.saved.save(path),
            None => Ok(()),
        }
    }
}
