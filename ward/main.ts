// ward：プロジェクトの開発の道具。入口。
// ガードは ward/.oxlintrc.json が持つ。
// 静的な import は oxlint が `node:` と相対パスだけに絞り、相対パスが `ward/` の外へ出ないことは tsconfig の `rootDir` が見る。
// 動的な import は imports.test.ts が丸ごと禁じる。
import { run } from "./cli.ts";

const code = await run(process.argv.slice(2));
process.exitCode = code;
