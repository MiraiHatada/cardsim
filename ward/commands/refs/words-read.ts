// `.devrepo` の `[refs]` の節から、`refs` が探す語を読む。
//
// 語そのものはここに置かない。開発のリポジトリの `[refs]` の節だけが持ち、公開版には無い。
// 節の中身の意味はこのファイルが決める（`ward/lib/devrepo.ts` の読み手は形だけを読む）。
import { DEVELOPMENT_MARK, type Entry, type Sections } from "../../lib/devrepo.ts";

/** `[refs]` の節の名前。 */
const REFS_SECTION = "refs";

/** 種類の名前。`[refs]` の1行の最初の欄。 */
const INTERNAL_DIRECTORY = "internal-directory";
const ROOT_DOCUMENT = "root-document";
const PRIVATE_DIRECTORY = "private-directory";
const DOC_PATH = "doc-path";
const TASK_AREA = "task-area";
const BATCH_WORD = "batch-word";
const AVOIDED_WORD_ASCII = "avoided-word-ascii";
const AVOIDED_WORD_DOTTED = "avoided-word-dotted";
const AVOIDED_WORD_JAPANESE = "avoided-word-japanese";
const AVOIDED_WORD_CASELESS = "avoided-word-caseless";

/** 知っている種類。 */
const KINDS: ReadonlySet<string> = new Set([
  INTERNAL_DIRECTORY,
  ROOT_DOCUMENT,
  PRIVATE_DIRECTORY,
  DOC_PATH,
  TASK_AREA,
  BATCH_WORD,
  AVOIDED_WORD_ASCII,
  AVOIDED_WORD_DOTTED,
  AVOIDED_WORD_JAPANESE,
  AVOIDED_WORD_CASELESS,
]);

/** `refs` が探す語。 */
export interface Words {
  /** 内部の文書のディレクトリ。 */
  readonly internalDirectory: string;
  /** 公開版に入れないルートの文書。 */
  readonly rootDocuments: readonly string[];
  /** 公開版に入れない、内部の文書のほかのディレクトリ（ルートからの前置き）。 */
  readonly privateDirectories: readonly string[];
  /** コードが引いてはいけないパスのルート（正規表現）。 */
  readonly docPath: string;
  /** タスク番号の分野（正規表現の選択肢）。 */
  readonly taskAreas: readonly string[];
  /** 作業の単位の語（正規表現の選択肢）。 */
  readonly batchWords: readonly string[];
  /** 公開版で使わない語：ASCIIの語の境界で見る語（正規表現の選択肢）。 */
  readonly avoidedWordsAscii: readonly string[];
  /** 公開版で使わない語：点で区切った略語（正規表現）。 */
  readonly avoidedWordDotted: string;
  /** 公開版で使わない語：境界を見ない語（正規表現の選択肢）。 */
  readonly avoidedWordsJapanese: readonly string[];
  /** 公開版で使わない語：大文字と小文字を区別しない語（正規表現の選択肢）。 */
  readonly avoidedWordsCaseless: readonly string[];
}

/**
 * `[refs]` の節を読む。
 *
 * 節が無い・知らない種類がある・1行も無い種類がある・1行だけの種類が2行以上ある・値が空、のどれかに当たれば誤りで落ちる。黙って空にしない。
 */
export function refsWords(sections: Sections): Words {
  const entries = sections.get(REFS_SECTION);
  if (entries === undefined) {
    throw new Error(`${DEVELOPMENT_MARK}: no [${REFS_SECTION}] section`);
  }
  const grouped = new Map<string, Entry[]>();
  for (const entry of entries) {
    if (!KINDS.has(entry.kind)) {
      throw new Error(
        `${DEVELOPMENT_MARK}:${entry.line}: unknown kind in [${REFS_SECTION}]: ${entry.kind}`,
      );
    }
    const bucket = grouped.get(entry.kind) ?? [];
    bucket.push(entry);
    grouped.set(entry.kind, bucket);
  }
  return {
    internalDirectory: one(grouped, INTERNAL_DIRECTORY),
    rootDocuments: list(grouped, ROOT_DOCUMENT),
    privateDirectories: list(grouped, PRIVATE_DIRECTORY),
    docPath: one(grouped, DOC_PATH),
    taskAreas: list(grouped, TASK_AREA),
    batchWords: list(grouped, BATCH_WORD),
    avoidedWordsAscii: list(grouped, AVOIDED_WORD_ASCII),
    avoidedWordDotted: one(grouped, AVOIDED_WORD_DOTTED),
    avoidedWordsJapanese: list(grouped, AVOIDED_WORD_JAPANESE),
    avoidedWordsCaseless: list(grouped, AVOIDED_WORD_CASELESS),
  };
}

/** 1行だけの種類の値。 */
function one(grouped: ReadonlyMap<string, readonly Entry[]>, kind: string): string {
  const entries = grouped.get(kind);
  if (entries === undefined) {
    throw new Error(`${DEVELOPMENT_MARK}: [${REFS_SECTION}] has no ${kind}`);
  }
  const first = entries[0];
  if (first === undefined) {
    throw new Error(`${DEVELOPMENT_MARK}: [${REFS_SECTION}] has no ${kind}`);
  }
  const second = entries[1];
  if (second !== undefined) {
    throw new Error(`${DEVELOPMENT_MARK}:${second.line}: ${kind} is written more than once`);
  }
  return valueOf(first);
}

/** 1行以上の種類の値（現れた順）。 */
function list(grouped: ReadonlyMap<string, readonly Entry[]>, kind: string): readonly string[] {
  const entries = grouped.get(kind);
  if (entries === undefined || entries.length === 0) {
    throw new Error(`${DEVELOPMENT_MARK}: [${REFS_SECTION}] has no ${kind}`);
  }
  return entries.map(valueOf);
}

/** 行の値。空の値は空の選択肢になって何にでも当たるので誤りにする。 */
function valueOf(entry: Entry): string {
  if (entry.value.length === 0) {
    throw new Error(`${DEVELOPMENT_MARK}:${entry.line}: the value of ${entry.kind} is empty`);
  }
  return entry.value;
}
