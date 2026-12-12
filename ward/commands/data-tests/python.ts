// pytest のテストの名前と、テストがデータを読む箇所。
import type { Violation } from "./data-tests.ts";
import { testsRelative } from "./paths.ts";

/** pytest が拾う名前か。 */
export function isPythonTest(rest: string): boolean {
  const name = rest.slice(rest.lastIndexOf("/") + 1);
  return name.startsWith("test_") && name.slice(-3).toLowerCase() === ".py";
}

/** Python のテストの接頭辞。 */
export function pythonViolations(file: string, rest: string, source: string): readonly Violation[] {
  const name = rest.slice(rest.lastIndexOf("/") + 1);
  const prefixed = name.startsWith("test_fetched_") || name.startsWith("test_captured_");
  const reads = pythonReads(source);
  let bare = name;
  while (bare.startsWith("test_")) {
    bare = bare.slice("test_".length);
  }
  if (reads.user) {
    return [
      {
        path: file,
        line: reads.line,
        message:
          `the Python test \`${name}\` reads the real data directory's user/; ` +
          "the captures for the tests are copied to data/dev/eye/sessions/",
      },
    ];
  }
  if (reads.reads && !prefixed) {
    return [
      {
        path: file,
        line: reads.line,
        message:
          `the Python test \`${name}\` reads the data; rename it to ` +
          `test_fetched_${bare} or test_captured_${bare}`,
      },
    ];
  }
  if (prefixed && !reads.reads) {
    return [
      {
        path: file,
        line: undefined,
        message: `the Python test \`${name}\` has a data prefix but reads no data`,
      },
    ];
  }
  return [];
}

/** Python のソースがデータを読むか、本物の `user/` を読むかと、その行。`user/` を読むならその行、読まないなら最初にデータを読む行を返す。 */
function pythonReads(source: string): {
  readonly reads: boolean;
  readonly user: boolean;
  readonly line: number | undefined;
} {
  const lines = source.split("\n");
  let first: number | undefined;
  for (let index = 0; index < lines.length; index += 1) {
    const code = (lines[index] ?? "").split("#")[0] ?? "";
    const literal = code.includes('"data"') || code.includes("'data'");
    const part = ['"fetched"', "'fetched'", '"user"', "'user'"].some((text) => code.includes(text));
    if (
      code.includes("data/fetched") ||
      code.includes("data/dev/eye") ||
      code.includes("data/user/eye") ||
      (literal && part)
    ) {
      first ??= index + 1;
      if (
        code.includes("data/user/") ||
        (literal && ['"user"', "'user'"].some((text) => code.includes(text)))
      ) {
        return { reads: true, user: true, line: index + 1 };
      }
    }
  }
  return { reads: first !== undefined, user: false, line: first };
}

/** 文字列リテラルの内側。接頭辞（`b`・`c`・`r`）・raw 文字列の `#`・引用符を落とす。 */
export function stringBody(text: string): string | undefined {
  const rest = text.replace(/^(?:br|cr|r|b|c)/u, "");
  const hashes = /^#*/u.exec(rest)?.[0].length ?? 0;
  const quoted = rest.slice(hashes);
  if (!quoted.startsWith('"')) {
    return undefined;
  }
  const body = quoted.slice(1);
  const end = body.length - 1 - hashes;
  return end < 0 ? undefined : body.slice(0, end);
}

/** 読む Python のテストか（`tests/` の下の pytest のテストだけ）。 */
export function isReadablePythonTest(path: string): boolean {
  const relative = testsRelative(path);
  return relative !== undefined && isPythonTest(relative[1]);
}
