// 起動時に適用するCPU制限のテスト。OSと Git の呼び出しを差し替え、ファイルは一時ディレクトリに置く。
import { deepStrictEqual, ok, rejects, strictEqual } from "node:assert";
import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { constants as osConstants, tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";

import { applyProcessorLimit, type LimitPorts } from "./processor-limit.ts";

const { PRIORITY_NORMAL, PRIORITY_BELOW_NORMAL, PRIORITY_LOW } = osConstants.priority;

/** `[processors]` を持つ目印。 */
const MARK = "[processors]\nlimit-file\t.agents/loop/limit.json\n";

/** 当てた値の記録。 */
interface Applied {
  readonly affinity: bigint[];
  readonly priority: number[];
  /** 本体のチェックアウトのパスを問い合わせた回数。 */
  asked: number;
}

/** 一時ディレクトリに作る2つのチェックアウト。`worktree` で実行し、設定は `main` に置く。 */
interface Trees {
  readonly worktree: string;
  readonly ports: LimitPorts;
  readonly applied: Applied;
}

/** 目印と設定を置いて `body` を走らせる。`null` のファイルは置かない。 */
async function withTrees(
  files: { readonly mark: string | null; readonly limit: string | null },
  now: { readonly affinity: bigint; readonly priority: number },
  body: (trees: Trees) => Promise<void>,
): Promise<void> {
  const root = await mkdtemp(join(tmpdir(), "ward-limit-"));
  try {
    const main = join(root, "main");
    const worktree = join(root, "worktree");
    await mkdir(join(main, ".agents", "loop"), { recursive: true });
    await mkdir(worktree, { recursive: true });
    if (files.mark !== null) {
      await writeFile(join(worktree, ".devrepo"), files.mark);
    }
    if (files.limit !== null) {
      await writeFile(join(main, ".agents", "loop", "limit.json"), files.limit);
    }
    const applied: Applied = { affinity: [], priority: [], asked: 0 };
    const ports: LimitPorts = {
      mainRoot: async () => {
        applied.asked += 1;
        return main;
      },
      affinity: () => now.affinity,
      setAffinity: (mask) => {
        applied.affinity.push(mask);
      },
      priority: () => now.priority,
      setPriority: (value) => {
        applied.priority.push(value);
      },
    };
    await body({ worktree, ports, applied });
  } finally {
    await rm(root, { recursive: true, force: true });
  }
}

/** 設定ファイルの内容。 */
function limit(processors: string, priority: string): string {
  return `{ "mode": "work", "processors": "${processors}", "priority": "${priority}" }\n`;
}

await test("an overlapping setting narrows to the shared processors and lowers the priority", async () => {
  await withTrees(
    { mark: MARK, limit: limit("0x0fff", "below-normal") },
    { affinity: 0xfff0n, priority: PRIORITY_NORMAL },
    async ({ worktree, ports, applied }) => {
      await applyProcessorLimit(worktree, ports);
      deepStrictEqual(applied.affinity, [0x0ff0n]);
      deepStrictEqual(applied.priority, [PRIORITY_BELOW_NORMAL]);
    },
  );
});

await test("a setting that shares no processor keeps the affinity of the caller", async () => {
  await withTrees(
    { mark: MARK, limit: limit("0x00ff", "idle") },
    { affinity: 0xff00n, priority: PRIORITY_BELOW_NORMAL },
    async ({ worktree, ports, applied }) => {
      await applyProcessorLimit(worktree, ports);
      deepStrictEqual(applied.affinity, []);
      deepStrictEqual(applied.priority, [PRIORITY_LOW]);
    },
  );
});

await test("a narrower affinity and a lower priority are not widened or raised", async () => {
  await withTrees(
    { mark: MARK, limit: limit("0xffff", "normal") },
    { affinity: 0x000fn, priority: PRIORITY_LOW },
    async ({ worktree, ports, applied }) => {
      await applyProcessorLimit(worktree, ports);
      deepStrictEqual(applied.affinity, []);
      deepStrictEqual(applied.priority, []);
    },
  );
});

await test("nothing is applied without the mark, the section or the file", async () => {
  const absent = [
    { mark: null, limit: "{" },
    { mark: "[refs]\n", limit: "{" },
    { mark: MARK, limit: null },
  ];
  for (const files of absent) {
    await withTrees(
      files,
      { affinity: 0xffffn, priority: PRIORITY_NORMAL },
      async ({ worktree, ports, applied }) => {
        await applyProcessorLimit(worktree, ports);
        deepStrictEqual(applied.affinity, []);
        deepStrictEqual(applied.priority, []);
        // 節が無ければ Git にも問い合わせない。
        strictEqual(applied.asked, files.mark === MARK ? 1 : 0);
      },
    );
  }
});

await test("a broken setting or a missing field is an error that names the file", async () => {
  const broken = [
    "{",
    '{\n  "mode": work\n}',
    "[]",
    '{ "mode": "work" }',
    '{ "processors": "0xfff", "priority": "idle" }',
    '{ "mode": "work", "priority": "idle" }',
    '{ "mode": "work", "processors": "0xfff" }',
    '{ "mode": "work", "processors": "fff", "priority": "idle" }',
    '{ "mode": "work", "processors": "0x0", "priority": "idle" }',
    '{ "mode": "work", "processors": "0xfff", "priority": "high" }',
  ];
  for (const text of broken) {
    await withTrees(
      { mark: MARK, limit: text },
      { affinity: 0xffffn, priority: PRIORITY_NORMAL },
      async ({ worktree, ports, applied }) => {
        await rejects(applyProcessorLimit(worktree, ports), (error: unknown) => {
          ok(error instanceof Error);
          ok(error.message.includes("limit.json"), error.message);
          ok(error.message.includes("pnpm zaako loop limit <mode>"), error.message);
          ok(!error.message.includes("\n"), error.message);
          return true;
        });
        deepStrictEqual(applied.affinity, []);
      },
    );
  }
});

await test("a broken section of the mark is an error", async () => {
  for (const mark of [
    "[processors]\n",
    "[processors]\nfile\tx.json\n",
    "[processors]\nlimit-file\t\n",
    `${MARK}limit-file\tother.json\n`,
  ]) {
    await withTrees(
      { mark, limit: null },
      { affinity: 0xffffn, priority: PRIORITY_NORMAL },
      async ({ worktree, ports }) => {
        await rejects(applyProcessorLimit(worktree, ports), /\.devrepo.*takes one line/u);
      },
    );
  }
});

await test("a setting that cannot be applied is an error that names the file", async () => {
  await withTrees(
    { mark: MARK, limit: limit("0x3", "idle") },
    { affinity: 0xffffn, priority: PRIORITY_NORMAL },
    async ({ worktree, ports }) => {
      const failing: LimitPorts = {
        ...ports,
        setAffinity: () => {
          throw new Error("refused");
        },
      };
      await rejects(
        applyProcessorLimit(worktree, failing),
        /limit\.json: cannot apply the limit: refused/u,
      );
    },
  );
});
