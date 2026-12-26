//! 目の起動設定をデータディレクトリに合わせて組み立てる。

use std::ffi::OsString;
use std::path::PathBuf;

use cardsim_eye_port::{EyeConfig, EyeError};

use crate::DataDirs;

/// 目の起動設定を作る。
///
/// `exe` を省くと、[`crate::EyePort::start`] はアプリと同じディレクトリの `cardsim-eye.exe` を使う。
/// `log_dir` を省くと、ログの出力先はデータディレクトリの `user/eye/logs` になる。
/// データディレクトリには `data_root` を使い、省略時は環境と設定から決める。
/// `data_root` を指定したときだけ、その値を目の環境変数 `CARDSIM_DATA_ROOT` に設定する。
pub fn eye_config(
    exe: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    data_root: Option<PathBuf>,
) -> Result<EyeConfig, EyeError> {
    eye_config_with(exe, log_dir, data_root, || DataDirs::from_env(None))
}

/// テストでプロセスの環境変数を書き換えずに済むよう、データディレクトリを決める関数を引数で受け取る。
fn eye_config_with(
    exe: Option<PathBuf>,
    log_dir: Option<PathBuf>,
    data_root: Option<PathBuf>,
    environment: impl FnOnce() -> Result<DataDirs, String>,
) -> Result<EyeConfig, EyeError> {
    let log_dir = match (log_dir, data_root.as_deref()) {
        (Some(dir), _) => dir,
        (None, Some(root)) => DataDirs::new(root).eye_captures().join("logs"),
        (None, None) => environment()
            .map_err(|error| EyeError::Spawn(format!("cannot find the data directories: {error}")))?
            .eye_captures()
            .join("logs"),
    };
    let env = data_root
        .map(|root| {
            (
                OsString::from(cardsim_files::dirs::ENV),
                root.into_os_string(),
            )
        })
        .into_iter()
        .collect();
    Ok(EyeConfig { exe, log_dir, env })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 引数だけでログの出力先が決まるのに環境を参照したら、テストを落とす。
    fn untouched_environment() -> Result<DataDirs, String> {
        panic!("the environment is not needed")
    }

    fn data_root_variable(root: &str) -> Vec<(OsString, OsString)> {
        vec![(OsString::from("CARDSIM_DATA_ROOT"), OsString::from(root))]
    }

    /// 渡した実行ファイルとログのディレクトリをそのまま使い、環境変数は足さない。
    #[test]
    fn a_given_log_directory_is_used_as_is() {
        let config = eye_config_with(
            Some(PathBuf::from("eye.exe")),
            Some(PathBuf::from("logs")),
            None,
            untouched_environment,
        )
        .expect("the config is made");
        assert_eq!(config.exe, Some(PathBuf::from("eye.exe")));
        assert_eq!(config.log_dir, PathBuf::from("logs"));
        assert!(config.env.is_empty());
    }

    /// 指定したデータディレクトリを目の環境変数に設定し、その下にログの出力先を置く。
    #[test]
    fn a_data_root_goes_into_the_eye_environment_and_the_log_directory() {
        let config = eye_config_with(
            None,
            None,
            Some(PathBuf::from("data-root")),
            untouched_environment,
        )
        .expect("the config is made");
        assert_eq!(
            config.log_dir,
            PathBuf::from("data-root")
                .join("user")
                .join("eye")
                .join("logs")
        );
        assert_eq!(config.env, data_root_variable("data-root"));
    }

    /// ログの出力先を指定しても、目の環境変数には指定したデータディレクトリを設定する。
    #[test]
    fn a_data_root_goes_into_the_eye_environment_beside_a_given_log_directory() {
        let config = eye_config_with(
            None,
            Some(PathBuf::from("logs")),
            Some(PathBuf::from("data-root")),
            untouched_environment,
        )
        .expect("the config is made");
        assert_eq!(config.log_dir, PathBuf::from("logs"));
        assert_eq!(config.env, data_root_variable("data-root"));
    }

    /// `log_dir` と `data_root` を省くと、環境から決めたデータディレクトリを使い、目に環境変数を追加しない。
    #[test]
    fn without_a_root_the_environment_gives_the_log_directory() {
        let config = eye_config_with(None, None, None, || Ok(DataDirs::new("from-environment")))
            .expect("the config is made");
        assert_eq!(
            config.log_dir,
            PathBuf::from("from-environment")
                .join("user")
                .join("eye")
                .join("logs")
        );
        assert!(config.env.is_empty());
    }

    /// 環境からデータディレクトリを決められなければ `EyeError::Spawn` を返す。
    #[test]
    fn an_unresolved_environment_is_a_spawn_error() {
        let error = eye_config_with(None, None, None, || Err("no root".to_string()))
            .expect_err("the data directories are not found");
        assert_eq!(
            error,
            EyeError::Spawn("cannot find the data directories: no root".to_string())
        );
    }
}
