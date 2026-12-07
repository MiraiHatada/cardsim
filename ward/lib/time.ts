// 開発の道具のログに使うUTC時刻。
//
// `YYYY-MM-DDTHH:MM:SSZ` 形式のUTC時刻と、ファイル名用にコロンを除いた形を返す。`check` と `fuzz` が使う。

/** 呼び出し時のUTC時刻を `YYYY-MM-DDTHH:MM:SSZ` 形式で返す。 */
export function nowUtc(): string {
  return utcFromMilliseconds(Date.now());
}

/** 呼び出し時のUTC時刻をファイル名用の `YYYY-MM-DDTHHMMSSZ` 形式で返す。Windows のファイル名で使えないコロンを除く。 */
export function fileStamp(): string {
  return nowUtc().replaceAll(":", "");
}

/** エポックからのミリ秒を `YYYY-MM-DDTHH:MM:SSZ` 形式にする。 */
export function utcFromMilliseconds(milliseconds: number): string {
  const date = new Date(milliseconds);
  const year = date.getUTCFullYear().toString().padStart(4, "0");
  const month = (date.getUTCMonth() + 1).toString().padStart(2, "0");
  const day = date.getUTCDate().toString().padStart(2, "0");
  const hours = date.getUTCHours().toString().padStart(2, "0");
  const minutes = date.getUTCMinutes().toString().padStart(2, "0");
  const seconds = date.getUTCSeconds().toString().padStart(2, "0");
  return `${year}-${month}-${day}T${hours}:${minutes}:${seconds}Z`;
}

/** エポックからの秒を `YYYY-MM-DDTHH:MM:SSZ` 形式にする（テストが知っている時刻を渡す）。 */
export function utcFromSeconds(seconds: number): string {
  return utcFromMilliseconds(seconds * 1000);
}
