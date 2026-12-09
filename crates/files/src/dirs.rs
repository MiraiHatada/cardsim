//! 利用者のデータディレクトリ（`fetched/`・`cache/`・`user/`・`recognition/`）の解決。
//!
//! 製品の既定のルートは `%LOCALAPPDATA%\cardsim`、開発のリポジトリは追跡する `.cargo/config.toml` の `CARDSIM_DATA_ROOT` が `<リポジトリ>/data` を指す。
//! 環境に値があればそちらが勝つ。
//! `cargo` と `pnpm ward` はこの設定を読み、子のプロセスに同じ値を渡す。
//! 別のデータディレクトリは `--data-root` で渡す。
//! ルートの下は `fetched/`・`cache/`・`user/`・`recognition/` に分かれる。
//! 開発だけのものは `dev` に置き、アプリは読まない。
//!
//! | ディレクトリ | 中身 |
//! | --- | --- |
//! | `fetched/` | 公式から取ったもの（`cards.json`・`details/`・`images/`・`glossary.json`・`keywords.json`・`faq.json`・`history/`） |
//! | `cache/` | 取得物から作り直せるもの（カードの目録 `catalog.bin`、目の索引 `eye/*.bin`） |
//! | `user/` | 利用者が作るもの（`cardsim.db`・撮影の `eye/`） |
//! | `recognition/` | 実機の画面から作った認識の成果物（数字の見本 `digits.bin`）。無ければその値は null |
//! | `dev` | 開発だけのもの（`svlabo` などの取得物、目の素材 `eye`）。アプリは読まない |
//!
//! 言語ごとのディレクトリ（カードの一覧・詳細・用語集・キーワード・前の版）は [`DataLang`] を受け取る。
//! 英語版は日本語版と同じ構造で、名前の後ろに `_en` が付く（`cards_en.json`・`details_en/`・`history_en/`）。
//! 画像は英語版を取らない（英語の絵は日本語と別の中身）。
//! FAQは日本語だけ。
//!
//! ルートの解決の順は、起動の引数 `--data-root`、`CARDSIM_DATA_ROOT`、設定のファイルの `data_root=`、既定の `%LOCALAPPDATA%\cardsim`。
//! `LOCALAPPDATA` も無ければ、どこを見たかを含むエラーにする。
//!
//! この型を `cardsim-app` ではなくここに置くのは、取得の例（`cardsim-fetch`）も同じディレクトリを解き、サービスの段の `cardsim-fetch` は窓口の段の `cardsim-app` を読まないため。
//! `cardsim-app` はこの型を出し直し、画面の側は `cardsim_app::DataDirs` を使う。
//! `fetched/` の中の言語ごとに変わる名前は `cardsim-raw` が持つ。
//! このモジュールはそれらをルートの下に組み立てる。

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use cardsim_data::DataLang;
use cardsim_raw::{FAQ_FILE, IMAGES_DIR, cards_file, details_dir, history_dir, terms_file};

/// データディレクトリのルートを指す環境変数。
pub const ENV: &str = "CARDSIM_DATA_ROOT";

/// 認識の成果物の置き場を、データディレクトリの `recognition/` から差し替える環境変数。
/// 開発のリポジトリは、追跡する `.cargo/config.toml` がその checkout の `recognition/` に向ける。
pub const RECOGNITION_ENV: &str = "CARDSIM_RECOGNITION_DIR";

/// 設定のファイルの、ルートを指す項目の名前。
pub const SETTINGS_KEY: &str = "data_root";

/// 既定のルートの、`%LOCALAPPDATA%` の下の名前。
pub const DEFAULT_DIR: &str = "cardsim";

/// データディレクトリのルートと、その下のディレクトリ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DataDirs {
    root: PathBuf,
    fetched: PathBuf,
    cache: PathBuf,
    user: PathBuf,
    recognition: PathBuf,
}

impl DataDirs {
    /// `root` の下の3つを決める。
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            fetched: root.join("fetched"),
            cache: root.join("cache"),
            user: root.join("user"),
            recognition: root.join("recognition"),
            root,
        }
    }

    /// データディレクトリのルート。
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 公式から取ったもの。
    pub fn fetched(&self) -> &Path {
        &self.fetched
    }

    /// 取得物から作り直せるもの。
    pub fn cache(&self) -> &Path {
        &self.cache
    }

    /// 利用者が作るもの。
    pub fn user(&self) -> &Path {
        &self.user
    }

    /// 実機の画面から作った認識の成果物。無ければ、その値は null にする。
    pub fn recognition(&self) -> &Path {
        &self.recognition
    }

    /// 認識の成果物の置き場を `dir` に差し替える。空の値は差し替えない。
    #[must_use]
    pub fn with_recognition(mut self, dir: Option<&OsStr>) -> Self {
        if let Some(dir) = dir.filter(|value| !value.is_empty()) {
            self.recognition = PathBuf::from(dir);
        }
        self
    }

    /// カードの一覧 `fetched/cards.json`（英語版は `fetched/cards_en.json`）。
    pub fn cards_json(&self, lang: DataLang) -> PathBuf {
        self.fetched.join(cards_file(lang))
    }

    /// カードの詳細 `fetched/details/`（英語版は `fetched/details_en/`）。
    pub fn details(&self, lang: DataLang) -> PathBuf {
        self.fetched.join(details_dir(lang))
    }

    /// カードの絵 `fetched/images/`。英語版は取らない。
    pub fn images(&self) -> PathBuf {
        self.fetched.join(IMAGES_DIR)
    }

    /// 用語集 `fetched/glossary.json`（英語版は `fetched/glossary_en.json`）。
    pub fn glossary(&self, lang: DataLang) -> PathBuf {
        self.fetched.join(terms_file("glossary", lang))
    }

    /// キーワードの説明 `fetched/keywords.json`（英語版は `fetched/keywords_en.json`）。
    pub fn keywords(&self, lang: DataLang) -> PathBuf {
        self.fetched.join(terms_file("keywords", lang))
    }

    /// FAQ `fetched/faq.json`。英語版は取らない。
    pub fn faq(&self) -> PathBuf {
        self.fetched.join(FAQ_FILE)
    }

    /// 取得物の前の版 `fetched/history/`（英語版は `fetched/history_en/`）。
    pub fn history(&self, lang: DataLang) -> PathBuf {
        self.fetched.join(history_dir(lang))
    }

    /// カードの目録の `.bin` を置く `cache/`。
    pub fn catalog_dir(&self) -> &Path {
        &self.cache
    }

    /// カードの絵の索引 `cache/eye/index.bin`。
    pub fn eye_index(&self) -> PathBuf {
        self.cache.join("eye").join("index.bin")
    }

    /// 盤面のテンプレートの索引 `cache/eye/board.bin`。
    pub fn eye_board(&self) -> PathBuf {
        self.cache.join("eye").join("board.bin")
    }

    /// すべてのカードの盤面のテンプレートの索引 `cache/eye/board-all.bin`。
    pub fn eye_board_all(&self) -> PathBuf {
        self.cache.join("eye").join("board-all.bin")
    }

    /// 利用者のDB（SQLite）`user/cardsim.db`。開くのは `cardsim-store` の `UserStore` だけ。
    pub fn user_db(&self) -> PathBuf {
        self.user.join("cardsim.db")
    }

    /// 目の撮影 `user/eye/`。
    pub fn eye_captures(&self) -> PathBuf {
        self.user.join("eye")
    }

    /// 1枚ずつ撮った画面 `user/eye/snaps/`。
    pub fn eye_snaps(&self) -> PathBuf {
        self.eye_captures().join("snaps")
    }

    /// 続けて撮った画面 `user/eye/sessions/`。
    pub fn eye_sessions(&self) -> PathBuf {
        self.eye_captures().join("sessions")
    }

    /// 開発だけのディレクトリ。アプリは読まない。
    pub fn dev(&self) -> PathBuf {
        self.root.join("dev")
    }

    /// 開発の目の素材の正解。
    pub fn dev_eye_cases(&self) -> PathBuf {
        self.dev().join("eye").join("cases")
    }

    /// 開発の目の素材から切り出した見本。
    pub fn dev_eye_samples(&self) -> PathBuf {
        self.dev().join("eye").join("samples")
    }

    /// 開発の目の素材から切り出した札。
    pub fn dev_eye_frames(&self) -> PathBuf {
        self.dev().join("eye").join("frames")
    }

    /// 開発だけの取得物（シャドラボ）。
    pub fn dev_svlabo(&self) -> PathBuf {
        self.dev().join("svlabo")
    }

    /// 開発だけの取得物（GameWith）。
    pub fn dev_gamewith(&self) -> PathBuf {
        self.dev().join("gamewith")
    }

    /// 開発だけの取得物（シャドウバースマガジン）。
    pub fn dev_svmagazine(&self) -> PathBuf {
        self.dev().join("svmagazine")
    }

    /// 開発だけの取得物（Wayback Machine）。
    pub fn dev_wayback(&self) -> PathBuf {
        self.dev().join("wayback")
    }

    /// ルートを決める。
    /// `requested`、`env`、`settings`、`local_app_data` の順に最初の値を使う。
    /// どれも無ければ、何を見たかを並べたエラーにする。
    pub fn resolve(
        requested: Option<&Path>,
        settings: Option<&Path>,
        env: Option<&OsStr>,
        local_app_data: Option<&OsStr>,
    ) -> Result<Self, String> {
        if let Some(root) = requested {
            return Ok(Self::new(root));
        }
        if let Some(root) = env.filter(|value| !value.is_empty()) {
            return Ok(Self::new(root));
        }
        if let Some(root) = settings {
            return Ok(Self::new(root));
        }
        if let Some(local) = local_app_data.filter(|value| !value.is_empty()) {
            return Ok(Self::new(Path::new(local).join(DEFAULT_DIR)));
        }
        Err(format!(
            "cannot decide the data root: --data-root is not given, {ENV} is not set, \
             the settings file has no `{SETTINGS_KEY}=`, and LOCALAPPDATA is not set"
        ))
    }

    /// 実行の環境変数と `LOCALAPPDATA` から解く。設定の値は呼んだ側が渡す。
    pub fn from_environment(
        requested: Option<&Path>,
        settings: Option<&Path>,
    ) -> Result<Self, String> {
        Self::resolve(
            requested,
            settings,
            std::env::var_os(ENV).as_deref(),
            std::env::var_os("LOCALAPPDATA").as_deref(),
        )
        .map(|dirs| dirs.with_recognition(std::env::var_os(RECOGNITION_ENV).as_deref()))
    }

    /// 実行の環境変数・設定のファイル・`LOCALAPPDATA` から解く。
    pub fn from_env(requested: Option<&Path>) -> Result<Self, String> {
        Self::from_environment(requested, settings_data_root().as_deref())
    }
}

/// 設定のファイルの場所 `%APPDATA%\cardsim\settings.txt`。
pub fn settings_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|dir| Path::new(&dir).join(DEFAULT_DIR).join("settings.txt"))
}

/// 設定のファイルの `data_root=` の値。
/// 無いか読めなければ `None`。
/// 同じ項目が複数あれば最後の値を採る（設定の読み方と同じ）。
pub fn settings_data_root() -> Option<PathBuf> {
    settings_data_root_at(&settings_path()?)
}

/// `path` の設定の `data_root=` の値。無いか読めなければ `None`。
pub fn settings_data_root_at(path: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(path).ok()?;
    data_root(&text)
}

/// 設定の本文の `data_root=` の値。空の値は無いものとして扱う。
pub fn data_root(text: &str) -> Option<PathBuf> {
    let mut found = None;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != SETTINGS_KEY {
            continue;
        }
        found = data_root_value(value);
    }
    found
}

/// 設定の `data_root=` の右側の値。空なら `None`。
pub fn data_root_value(value: &str) -> Option<PathBuf> {
    let value = value.trim();
    (!value.is_empty()).then(|| PathBuf::from(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        Path::new("roots").join(name)
    }

    /// データディレクトリの下のパスは、ルートからの組み立てだけで決まる。
    #[test]
    fn the_places_are_below_the_root() {
        let dirs = DataDirs::new("base");
        assert_eq!(dirs.root(), Path::new("base"));
        assert_eq!(dirs.fetched(), Path::new("base/fetched"));
        assert_eq!(dirs.cache(), Path::new("base/cache"));
        assert_eq!(dirs.user(), Path::new("base/user"));
        assert_eq!(dirs.recognition(), Path::new("base/recognition"));
        assert_eq!(
            dirs.cards_json(DataLang::Ja),
            Path::new("base/fetched/cards.json")
        );
        assert_eq!(
            dirs.cards_json(DataLang::En),
            Path::new("base/fetched/cards_en.json")
        );
        assert_eq!(
            dirs.details(DataLang::Ja),
            Path::new("base/fetched/details")
        );
        assert_eq!(
            dirs.details(DataLang::En),
            Path::new("base/fetched/details_en")
        );
        assert_eq!(
            dirs.glossary(DataLang::En),
            Path::new("base/fetched/glossary_en.json")
        );
        assert_eq!(
            dirs.keywords(DataLang::En),
            Path::new("base/fetched/keywords_en.json")
        );
        assert_eq!(
            dirs.history(DataLang::En),
            Path::new("base/fetched/history_en")
        );
        assert_eq!(dirs.images(), Path::new("base/fetched/images"));
        assert_eq!(dirs.eye_index(), Path::new("base/cache/eye/index.bin"));
        assert_eq!(dirs.user_db(), Path::new("base/user/cardsim.db"));
        assert_eq!(dirs.eye_snaps(), Path::new("base/user/eye/snaps"));
        assert_eq!(dirs.dev(), Path::new("base/dev"));
        assert_eq!(dirs.dev_eye_cases(), Path::new("base/dev/eye/cases"));
        assert_eq!(dirs.dev_eye_samples(), Path::new("base/dev/eye/samples"));
        assert_eq!(dirs.dev_eye_frames(), Path::new("base/dev/eye/frames"));
        assert_eq!(dirs.dev_svlabo(), Path::new("base/dev/svlabo"));
        assert_eq!(dirs.dev_gamewith(), Path::new("base/dev/gamewith"));
        assert_eq!(dirs.dev_svmagazine(), Path::new("base/dev/svmagazine"));
        assert_eq!(dirs.dev_wayback(), Path::new("base/dev/wayback"));
    }

    /// 引数・環境変数・設定・既定の順に、最初の値を使う。
    #[test]
    fn the_first_source_that_has_a_value_wins() {
        let env = OsStr::new("from-env");
        let local = OsStr::new("local");
        let settings = root("from-settings");

        let dirs = DataDirs::resolve(
            Some(Path::new("from-arg")),
            Some(&settings),
            Some(env),
            Some(local),
        )
        .expect("the argument wins");
        assert_eq!(dirs.root(), Path::new("from-arg"));

        let dirs = DataDirs::resolve(None, Some(&settings), Some(env), Some(local))
            .expect("the environment wins over the settings");
        assert_eq!(dirs.root(), Path::new("from-env"));

        let dirs = DataDirs::resolve(None, Some(&settings), None, Some(local))
            .expect("the settings win over the default");
        assert_eq!(dirs.root(), settings);

        let dirs = DataDirs::resolve(None, None, None, Some(local)).expect("the default");
        assert_eq!(dirs.root(), Path::new("local").join(DEFAULT_DIR));
    }

    /// 空の環境変数は無いものとして扱い、次の出どころへ進む。
    #[test]
    fn an_empty_environment_variable_is_skipped() {
        let dirs = DataDirs::resolve(None, None, Some(OsStr::new("")), Some(OsStr::new("local")))
            .expect("the default");
        assert_eq!(dirs.root(), Path::new("local").join(DEFAULT_DIR));
    }

    /// `LOCALAPPDATA` も無ければ、どこを見たかを含むエラーにする。
    #[test]
    fn no_root_at_all_is_an_error_that_lists_the_sources() {
        let error = DataDirs::resolve(None, None, None, None).expect_err("no root");
        for source in ["--data-root", ENV, SETTINGS_KEY, "LOCALAPPDATA"] {
            assert!(error.contains(source), "{error}");
        }
    }

    /// 設定の `data_root=` を、最後の値を採って読む。
    #[test]
    fn the_settings_file_supplies_the_root() {
        let text = "theme=dark\ndata_root=C:\\one\ndata_root=C:\\two\n";
        assert_eq!(data_root(text), Some(PathBuf::from("C:\\two")));
        assert_eq!(data_root("theme=dark\n"), None);
        assert_eq!(data_root("data_root=\n"), None);
        assert_eq!(data_root("data_root=x\n"), Some(PathBuf::from("x")));
    }

    #[test]
    fn the_recognition_directory_can_be_moved_out_of_the_data_root() {
        let dirs = DataDirs::new("base").with_recognition(Some(OsStr::new("repo/recognition")));
        assert_eq!(dirs.recognition(), Path::new("repo/recognition"));
        assert_eq!(dirs.user(), Path::new("base/user"));

        // 値が無いか空なら、データディレクトリの下のまま。
        let dirs = DataDirs::new("base").with_recognition(Some(OsStr::new("")));
        assert_eq!(dirs.recognition(), Path::new("base/recognition"));
        let dirs = DataDirs::new("base").with_recognition(None);
        assert_eq!(dirs.recognition(), Path::new("base/recognition"));
    }
}
