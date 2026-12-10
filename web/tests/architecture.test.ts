import { expect, test } from "bun:test";
import { cp, mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";

test("application imports stay inside their declared layers", async () => {
  const web = resolve(import.meta.dir, "..");
  const dir = await mkdtemp(join(tmpdir(), "unidone-architecture-"));
  try {
    for (const file of [
      ".dependency-cruiser.mjs",
      "tsconfig.json",
      "package.json",
    ]) {
      await cp(join(web, file), join(dir, file));
    }
    const files = {
      "src/app/page.ts":
        'import "../common/task"; import "../../scripts/check"; import "../features/tasks";',
      "src/common/task.ts": 'import "../features/tasks/internal";',
      "src/features/tasks/index.ts":
        'import "./internal"; import "../../shared/text";',
      "src/features/tasks/internal.ts": "export {};",
      "src/shared/text.ts": "export {};",
      "scripts/check.ts": "export {};",
    };
    for (const [path, source] of Object.entries(files)) {
      await mkdir(dirname(join(dir, path)), { recursive: true });
      await writeFile(join(dir, path), source);
    }
    const child = Bun.spawn(
      [
        join(web, "node_modules/.bin/depcruise"),
        "--config",
        ".dependency-cruiser.mjs",
        "--output-type",
        "json",
        "src",
      ],
      { cwd: dir },
    );
    const result = await new Response(child.stdout).json();
    const violations = result.summary.violations
      .map((item: { from: string; to: string }) =>
        [item.from, item.to].join(" -> "),
      )
      .sort();
    expect(violations).toEqual([
      "src/app/page.ts -> scripts/check.ts",
      "src/app/page.ts -> src/common/task.ts",
      "src/common/task.ts -> src/features/tasks/internal.ts",
    ]);
    await child.exited;
  } finally {
    await rm(dir, { recursive: true, force: true });
  }
});
