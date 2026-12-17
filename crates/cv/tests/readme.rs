//! READMEの公開APIの表が、公開の関数を漏れなく正しいパスで載せていることを確かめる。

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// 行頭の `pub fn`・`pub struct` の名前を、公開のパスにして集める。
///
/// `unreachable_pub` の検査により、行頭の `pub` の項目はクレートの外から見える。
/// モジュールのパスに入るのは、親が `pub mod` で宣言したものだけ。
fn collect(
    directory: &Path,
    root: &str,
    prefix: &str,
    functions: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
) {
    let parent = fs::read_to_string(directory.join(root)).expect("the module file");
    items(&parent, prefix, functions, types);
    for entry in fs::read_dir(directory).expect("the source directory") {
        let path = entry.expect("a directory entry").path();
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("a UTF-8 name");
        let public = parent
            .lines()
            .any(|line| line == format!("pub mod {stem};"));
        let inner = if public {
            format!("{prefix}{stem}::")
        } else {
            prefix.to_string()
        };
        if path.is_dir() {
            collect(&path, "mod.rs", &inner, functions, types);
        } else if path.file_name().is_some_and(|name| name != root) && stem != "paths" {
            let text = fs::read_to_string(&path).expect("a source file");
            items(&text, &inner, functions, types);
        }
    }
}

fn items(text: &str, prefix: &str, functions: &mut BTreeSet<String>, types: &mut BTreeSet<String>) {
    for line in text.lines() {
        for (keyword, found) in [("pub fn ", &mut *functions), ("pub struct ", &mut *types)] {
            if let Some(rest) = line.strip_prefix(keyword) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                found.insert(format!("{prefix}{name}"));
            }
        }
    }
}

#[test]
fn the_readme_table_lists_every_public_function_by_its_path() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut functions, mut types) = (BTreeSet::new(), BTreeSet::new());
    collect(&root.join("src"), "lib.rs", "", &mut functions, &mut types);

    let readme = fs::read_to_string(root.join("README.md")).expect("the README");
    let (_, table) = readme.split_once("## 公開API").expect("the API section");
    let listed: BTreeSet<String> = table
        .lines()
        .filter(|line| line.starts_with("| `"))
        .flat_map(|line| {
            line.split('|')
                .nth(2)
                .expect("a path column")
                .split('`')
                .skip(1)
                .step_by(2)
        })
        .map(str::to_string)
        .collect();

    let missing: Vec<_> = functions.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "public functions missing from the table: {missing:?}"
    );
    let unknown: Vec<_> = listed
        .iter()
        .filter(|path| !functions.contains(*path) && !types.contains(*path))
        .collect();
    assert!(
        unknown.is_empty(),
        "paths in the table that do not exist: {unknown:?}"
    );
}
