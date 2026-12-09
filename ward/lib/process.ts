// 子のプロセスを起こす唯一のAPI。プログラムの名前と引数は分けて受け（引数は配列）、シェルを通さない。
// `node:child_process` を import してよいのはこのファイルだけ（ward/.oxlintrc.json の overrides）。
import { Buffer } from "node:buffer";
import { spawn } from "node:child_process";
import type { Readable } from "node:stream";

/** 子のプロセスの結果。 */
export interface ProcessResult {
  readonly code: number;
  readonly stdout: Buffer;
  readonly stderr: Buffer;
}

/** 子のプロセスへの入力と環境。 */
export interface ProcessOptions {
  /** 標準入力に書く内容。省くと標準入力を開かない。 */
  readonly input?: string;
  /** 親の環境に足す変数。 */
  readonly env?: Readonly<Record<string, string>>;
  /** 親の環境を写さず、`env` だけを渡す（テストの実行ファイルに Cargo の環境をそのまま渡さないため）。 */
  readonly replaceEnv?: boolean;
}

/** プログラムを引数の配列で起こし、終わるまで待つ。 */
export async function runProcess(
  program: string,
  args: readonly string[],
  cwd: string,
  options: ProcessOptions = {},
): Promise<ProcessResult> {
  return await new Promise<ProcessResult>((resolve, reject) => {
    const child = spawn(program, [...args], {
      cwd,
      shell: false,
      windowsHide: true,
      stdio: [options.input === undefined ? "ignore" : "pipe", "pipe", "pipe"],
      env:
        options.replaceEnv === true
          ? (options.env ?? {})
          : options.env === undefined
            ? process.env
            : { ...process.env, ...options.env },
    });
    const stdout: Buffer[] = [];
    const stderr: Buffer[] = [];
    child.stdout?.on("data", (chunk: Buffer) => {
      stdout.push(chunk);
    });
    child.stderr?.on("data", (chunk: Buffer) => {
      stderr.push(chunk);
    });
    if (options.input !== undefined && child.stdin !== null) {
      child.stdin.on("error", (error) => {
        reject(error);
      });
      child.stdin.end(options.input);
    }
    child.on("error", (error) => {
      reject(error);
    });
    child.on("close", (code) => {
      resolve({
        code: code ?? 1,
        stdout: Buffer.concat(stdout),
        stderr: Buffer.concat(stderr),
      });
    });
  });
}

/** 子のプロセスの出力の1行。改行を含む。最後の行は改行を含まないことがある。 */
export interface OutputLine {
  readonly stream: "stdout" | "stderr";
  readonly bytes: Buffer;
}

/** 子のプロセスの出力の1行を受け取る関数。 */
export type OutputHandler = (line: OutputLine) => Promise<void>;

/** 出力の1行を、そのストリーム（標準出力か標準エラー）へ書く。 */
export function writeOutputLine(line: OutputLine): Promise<void> {
  const stream = line.stream === "stdout" ? process.stdout : process.stderr;
  return new Promise((resolve, reject) => {
    stream.write(line.bytes, (error) => {
      if (error === null || error === undefined) {
        resolve();
      } else {
        reject(error);
      }
    });
  });
}

/** 出力を1行ずつ `handle` に渡す。改行で終わらない最後の行も渡す。 */
export async function relayLines(
  stream: Readable,
  name: OutputLine["stream"],
  handle: OutputHandler,
): Promise<void> {
  let pending: Buffer = Buffer.alloc(0);
  let tail: Promise<void> = Promise.resolve();
  let failure: Error | undefined;
  const deliver = (bytes: Buffer): void => {
    tail = tail.then(async () => {
      if (failure !== undefined) {
        return;
      }
      try {
        await handle({ stream: name, bytes });
      } catch (error) {
        failure = error instanceof Error ? error : new Error(String(error));
      }
    });
  };
  await new Promise<void>((resolve, reject) => {
    stream.on("data", (chunk: Buffer) => {
      pending = pending.length === 0 ? chunk : Buffer.concat([pending, chunk]);
      let newline = pending.indexOf(0x0a);
      while (newline >= 0) {
        deliver(pending.subarray(0, newline + 1));
        pending = pending.subarray(newline + 1);
        newline = pending.indexOf(0x0a);
      }
    });
    stream.on("end", resolve);
    stream.on("error", reject);
  });
  if (pending.length > 0) {
    deliver(pending);
  }
  await tail;
  if (failure !== undefined) {
    throw failure;
  }
}

/** `streamProcess` の指定。 */
export interface StreamOptions {
  /** 親の環境に足す変数。 */
  readonly env?: Readonly<Record<string, string>>;
  /** 出力の1行を受け取る。呼び出しは重ならず、同じストリームの行は届いた順に渡る。 */
  readonly handle: OutputHandler;
}

/** プログラムを引数の配列で起こし、出力を1行ずつ `handle` に渡す。終わるまで待ち、終了コードを返す。 */
export async function streamProcess(
  program: string,
  args: readonly string[],
  cwd: string,
  options: StreamOptions,
): Promise<number> {
  const child = spawn(program, [...args], {
    cwd,
    shell: false,
    windowsHide: true,
    stdio: ["ignore", "pipe", "pipe"],
    env: options.env === undefined ? process.env : { ...process.env, ...options.env },
  });
  const closed = new Promise<number>((resolve, reject) => {
    child.on("error", reject);
    child.on("close", (code) => {
      resolve(code ?? 1);
    });
  });
  let chain: Promise<void> = Promise.resolve();
  const handle = (line: OutputLine): Promise<void> => {
    const next = chain.then(() => options.handle(line));
    chain = next.then(
      () => undefined,
      () => undefined,
    );
    return next;
  };
  // 終わりと2本の中継を一度に待つ。中継の失敗を、終わりを待つ間も受け手のある拒否にする。
  const [code] = await Promise.all([
    closed,
    relayLines(child.stdout, "stdout", handle),
    relayLines(child.stderr, "stderr", handle),
  ]);
  return code;
}
