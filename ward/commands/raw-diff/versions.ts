// 版の指定（`current`・取得日時・パス）を、history と今のファイルに解決する。
import { readdir, readFile, stat } from "node:fs/promises";
import { extname, join, resolve } from "node:path";

import { exists } from "../../lib/fs.ts";
import { describeError, isRecord, parseJson } from "../../lib/json.ts";
import { compareCodePoints } from "../../lib/order.ts";
import { quoted } from "./report.ts";

/** 比べる一次資料の種類。 */
export const KINDS = ["cards", "glossary", "keywords", "faq"] as const;

// --- 版 ---------------------------------------------------------------------

/** 表示するパスと、実際に開くパス。 */
export interface Place {
  /** 表示するパス（リポジトリのルートからの相対、または渡されたとおりの形）。 */
  readonly shown: string;
  /** 開くパス（絶対）。 */
  readonly full: string;
}

/** 表示するパスから、開くパスとの組を作る。相対パスはルートから解く。 */
export function placeAt(root: string, shown: string): Place {
  return { shown, full: resolve(root, shown) };
}

/** `data/fetched`。リポジトリのルートからの場所。 */
export function rawDir(root: string): Place {
  return placeAt(root, join("data", "fetched"));
}

/** history のファイル。 */
export interface HistoryFile {
  readonly name: string;
  readonly place: Place;
}

/** ファイル名から拡張子を除いたもの。 */
function stemOf(name: string): string {
  const extension = extname(name);
  return extension === "" ? name : name.slice(0, name.length - extension.length);
}

/** history のファイル名の取得日時の部分（拡張子と `<kind>-` を除いた残り）。 */
export function stampOfFile(kind: string, name: string): string {
  return Array.from(stemOf(name))
    .slice(Array.from(`${kind}-`).length)
    .join("");
}

/** `history/<kind>-<取得日時>.json` を名前の順に返す。history を読めなければ空。 */
export async function historyFiles(kind: string, raw: Place): Promise<readonly HistoryFile[]> {
  const directory = join(raw.full, "history");
  let names: string[];
  try {
    names = await readdir(directory);
  } catch {
    names = [];
  }
  const prefix = `${kind}-`;
  const files: HistoryFile[] = [];
  for (const name of names) {
    if (!name.startsWith(prefix) || extname(name).toLowerCase() !== ".json") {
      continue;
    }
    files.push({
      name,
      place: {
        shown: join(raw.shown, "history", name),
        full: join(directory, name),
      },
    });
  }
  files.sort((left, right) => compareCodePoints(left.name, right.name));
  return files;
}

/** 時刻をUTCのISO 8601にする（`+00:00`、マイクロ秒が0でなければ小数6桁）。 */
export function isoUtc(mtimeNs: bigint): string {
  // ナノ秒の整数からマイクロ秒に丸める（ちょうど半分は偶数の側）。浮動小数のミリ秒を経るとマイクロ秒の桁が丸め誤差に埋もれる。
  // 1970年より前の時刻は0にする。
  const total = Number(roundToMicros(mtimeNs < 0n ? 0n : mtimeNs));
  const seconds = Math.floor(total / 1_000_000);
  const micros = total - seconds * 1_000_000;
  const days = Math.floor(seconds / 86_400);
  const secondsOfDay = seconds - days * 86_400;
  const [year, month, day] = civilFromDays(days);
  const hour = Math.floor(secondsOfDay / 3600);
  const minute = Math.floor((secondsOfDay % 3600) / 60);
  const second = secondsOfDay % 60;
  const fraction = micros === 0 ? "" : `.${String(micros).padStart(6, "0")}`;
  return `${pad(year, 4)}-${pad(month, 2)}-${pad(day, 2)}T${pad(hour, 2)}:${pad(minute, 2)}:${pad(second, 2)}${fraction}+00:00`;
}

function pad(value: number, width: number): string {
  return String(value).padStart(width, "0");
}

/** 0以上のナノ秒をマイクロ秒に丸める。ちょうど半分は偶数の側へ。 */
function roundToMicros(nanos: bigint): bigint {
  const micros = nanos / 1000n;
  const rest = nanos % 1000n;
  if (rest > 500n || (rest === 500n && micros % 2n === 1n)) {
    return micros + 1n;
  }
  return micros;
}

/** 1970-01-01からの日数を、年・月・日に直す。 */
function civilFromDays(days: number): readonly [number, number, number] {
  const z = days + 719_468;
  const era = Math.trunc((z >= 0 ? z : z - 146_096) / 146_097);
  const dayOfEra = z - era * 146_097;
  const yearOfEra = Math.floor(
    (dayOfEra -
      Math.floor(dayOfEra / 1460) +
      Math.floor(dayOfEra / 36_524) -
      Math.floor(dayOfEra / 146_096)) /
      365,
  );
  const year = yearOfEra + era * 400;
  const dayOfYear =
    dayOfEra - (365 * yearOfEra + Math.floor(yearOfEra / 4) - Math.floor(yearOfEra / 100));
  const monthPosition = Math.floor((5 * dayOfYear + 2) / 153);
  const day = dayOfYear - Math.floor((153 * monthPosition + 2) / 5) + 1;
  const month = monthPosition < 10 ? monthPosition + 3 : monthPosition - 9;
  return [month <= 2 ? year + 1 : year, month, day];
}

/** ファイルの `fetched_at`。記録が無ければファイルの更新日時を使う。 */
export async function fetchedAtOf(path: Place, data: unknown): Promise<string> {
  if (isRecord(data) && typeof data["fetched_at"] === "string") {
    return data["fetched_at"];
  }
  try {
    const info = await stat(path.full, { bigint: true });
    return isoUtc(info.mtimeNs);
  } catch {
    return "";
  }
}

/**
 * 版の指定をファイルに解決する。`current` は今のファイル。`.json` で終わる実在するパスはそのファイル。
 * それ以外は history のファイルの取得日時の頭。
 */
export async function resolveVersion(
  root: string,
  kind: string,
  version: string,
  raw: Place,
): Promise<Place> {
  if (version === "current") {
    return placeAt(root, join(raw.shown, `${kind}.json`));
  }
  const direct = placeAt(root, version);
  if (extname(version).toLowerCase() === ".json" && (await exists(direct.full))) {
    return direct;
  }
  const files = await historyFiles(kind, raw);
  const hits = files.filter((file) => stampOfFile(kind, file.name).startsWith(version));
  const hit = hits[0];
  if (hits.length !== 1 || hit === undefined) {
    const names = files.map((file) => file.name);
    throw new Error(
      `${kind} version ${quoted(version)} matches ${hits.length} history files; have: ${
        names.length === 0 ? "(none)" : names.join(", ")
      }`,
    );
  }
  return hit.place;
}

/** 文を1行にする（標準エラーに出す誤りは1行）。 */
function oneLine(text: string): string {
  return text.replace(/\s*[\r\n]+\s*/gu, " ");
}

/** ファイルを読めない誤り。パスと理由を添える。`detail` は呼び出し側が1行にして渡す。 */
function cannotRead(shown: string, detail: string, cause: unknown): Error {
  return new Error(`cannot read ${shown}: ${detail}`, { cause });
}

/** ファイルを読み、JSONとして返す。 */
export async function load(path: Place): Promise<unknown> {
  let text: string;
  try {
    // 壊れたUTF-8を置き換え文字（`U+FFFD`）にして黙って読まないよう、厳密に読む。BOMは落とさない。
    text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(
      await readFile(path.full),
    );
  } catch (error) {
    throw cannotRead(path.shown, oneLine(describeError(error)), error);
  }
  try {
    return parseJson(text, path.shown);
  } catch (error) {
    // `parseJson` の文は先頭にパスが付く。同じパスを2度書かないように外し、`cannot read` の形にする。
    const prefix = `${path.shown}: `;
    const message = oneLine(describeError(error));
    const detail = message.startsWith(prefix) ? message.slice(prefix.length) : message;
    throw cannotRead(path.shown, detail, error);
  }
}
