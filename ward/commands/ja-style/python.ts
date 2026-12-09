// Python のコメントと docstring。字句解析と構文解析は Python に任せる。
import type { Prose } from "../../lib/ja-style-read.ts";
import { trimWhitespace } from "../../lib/ja-style-read.ts";
import { describeError, isRecord } from "../../lib/json.ts";
import { type ProcessResult, runProcess } from "../../lib/process.ts";

/**
 * コメントの本文と docstring の行を Python から受け取る。
 *
 * 構文木を読まないと docstring の範囲が決まらないので、字句解析と構文解析は Python に任せる。
 * 標準入力は `[[パス, 本文], …]` のJSON、標準出力は `{パス: {行番号: 本文}}` のJSON。
 */
const PYTHON_PROSE = `
import ast, io, json, sys, tokenize
files = json.loads(sys.stdin.buffer.read().decode("utf-8"))
result = {}
for path, text in files:
    src = text.replace("\\r\\n", "\\n")
    lines = src.split("\\n")
    out = {}
    try:
        for token in tokenize.generate_tokens(io.StringIO(src).readline):
            if token.type == tokenize.COMMENT:
                out[token.start[0]] = lines[token.start[0] - 1][token.start[1]:]
    except (tokenize.TokenError, IndentationError, SyntaxError):
        pass
    try:
        tree = ast.parse(src)
    except SyntaxError:
        result[path] = out
        continue
    for node in ast.walk(tree):
        if not isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            continue
        body = node.body
        if not body:
            continue
        first = body[0]
        if not (isinstance(first, ast.Expr) and isinstance(first.value, ast.Constant) and isinstance(first.value.value, str)):
            continue
        last = first.end_lineno or first.lineno
        for number in range(first.lineno, last + 1):
            if 1 <= number <= len(lines):
                out[number] = lines[number - 1]
    result[path] = out
sys.stdout.write(json.dumps(result, ensure_ascii=False))
`;

/** 範囲に入る Python のファイルをまとめて1回で読む。 */
export async function pythonProse(
  root: string,
  files: readonly { readonly path: string; readonly source: string }[],
): Promise<Map<string, Prose>> {
  const out = new Map<string, Prose>();
  if (files.length === 0) {
    return out;
  }
  // 字句と構文の読みは Python の版で変わるので、ルートの `.python-version` の版で読む。
  // Python を用意するのは uv だけにし、PATH の python や `.venv` を探さない。
  const input = JSON.stringify(files.map((file) => [file.path, file.source]));
  let result: ProcessResult;
  try {
    result = await runProcess("uv", ["run", "--no-project", "python", "-c", PYTHON_PROSE], root, {
      input,
      env: { PYTHONUTF8: "1", PYTHONIOENCODING: "utf-8" },
    });
  } catch (error) {
    throw new Error(`cannot run uv: ${describeError(error)}`, { cause: error });
  }
  if (result.code !== 0) {
    throw new Error(`uv run python failed: ${result.stderr.toString("utf8").trim()}`);
  }
  return pythonProseOfOutput(result.stdout.toString("utf8"));
}

/** Python の標準出力（`{パス: {行番号: 本文}}` のJSON）を、パスごとのコメント・本文にする。 */
export function pythonProseOfOutput(stdout: string): Map<string, Prose> {
  const text = trimWhitespace(stdout);
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch (error) {
    throw new Error(
      `cannot read the python docstrings from the output ${JSON.stringify(text)}: ${describeError(error)}`,
      { cause: error },
    );
  }
  if (!isRecord(parsed)) {
    throw new Error(`the python docstrings are not an object: ${JSON.stringify(text)}`);
  }
  const out = new Map<string, Prose>();
  for (const [path, value] of Object.entries(parsed)) {
    out.set(path, pythonProseOfValue(value));
  }
  return out;
}

/** Python の出力の値（行番号から本文へ）を読む。 */
function pythonProseOfValue(value: unknown): Prose {
  const prose: Prose = new Map();
  if (!isRecord(value)) {
    return prose;
  }
  for (const [key, body] of Object.entries(value)) {
    if (!/^[0-9]+$/.test(key) || typeof body !== "string") {
      continue;
    }
    prose.set(Number(key), body);
  }
  return prose;
}
