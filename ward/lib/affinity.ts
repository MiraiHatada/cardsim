// このプロセスの論理プロセッサのアフィニティを Win32 で読み書きする。
//
// Node の標準APIではアフィニティを読み書きできない。`ward` で `koffi` を読み込めるのはこのファイルだけ。
// `kernel32.dll` は初めてアフィニティを読み書きするときに開く。
import koffi from "koffi";

/** 引数と戻り値を `unknown` にしたネイティブ関数。 */
type Native = (...args: readonly unknown[]) => unknown;

/** `kernel32.dll` から呼び出す関数。 */
interface Kernel32 {
  readonly currentProcess: Native;
  readonly getAffinity: Native;
  readonly setAffinity: Native;
}

/** 初回の呼び出しで取得した関数。呼び出すまでは `undefined`。 */
let opened: Kernel32 | undefined;

/** `kernel32.dll` から取得した関数を返す。2度目からは再利用する。 */
function kernel32(): Kernel32 {
  if (opened === undefined) {
    const library = koffi.load("kernel32.dll");
    const currentProcess: Native = library.func("void * __stdcall GetCurrentProcess()");
    const getAffinity: Native = library.func(
      "int __stdcall GetProcessAffinityMask(void *, _Out_ uint64_t *, _Out_ uint64_t *)",
    );
    const setAffinity: Native = library.func(
      "int __stdcall SetProcessAffinityMask(void *, uint64_t)",
    );
    opened = { currentProcess, getAffinity, setAffinity };
  }
  return opened;
}

/** `koffi` が返す64ビットのマスクを `bigint` に揃える。 */
function maskOf(value: unknown): bigint {
  if (typeof value === "bigint") {
    return value;
  }
  if (typeof value === "number" && Number.isSafeInteger(value)) {
    return BigInt(value);
  }
  throw new Error("GetProcessAffinityMask returned no mask");
}

/** このプロセスが使える論理プロセッサと、マシンにある論理プロセッサ。 */
export interface AffinityMasks {
  readonly process: bigint;
  readonly system: bigint;
}

/** 今のアフィニティを読む。 */
export function readAffinity(): AffinityMasks {
  const api = kernel32();
  const own: unknown[] = [0];
  const system: unknown[] = [0];
  if (api.getAffinity(api.currentProcess(), own, system) === 0) {
    throw new Error("GetProcessAffinityMask failed");
  }
  return { process: maskOf(own[0]), system: maskOf(system[0]) };
}

/** このプロセスのアフィニティを替える。以後に起こす子も継ぐ。 */
export function writeAffinity(mask: bigint): void {
  const api = kernel32();
  if (api.setAffinity(api.currentProcess(), mask) === 0) {
    throw new Error(`SetProcessAffinityMask(0x${mask.toString(16)}) failed`);
  }
}
