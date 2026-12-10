import { readFile, rename, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { root, readTree } from "./project";
import { registry } from "./environment";
import { resolveCandidates } from "./resolver";
import { verifyLock } from "./verify";

const lockPath = join(root, "bun.lock");
switch (process.argv[2]) {
  case "lock": {
    const lockText = await resolveCandidates();
    await verifyLock(readTree(lockText));
    const candidate = lockPath + "." + crypto.randomUUID();
    await writeFile(candidate, lockText);
    await rename(candidate, lockPath);
    break;
  }
  case "install": {
    readTree(await readFile(lockPath, "utf8"));
    const child = Bun.spawn(
      [
        process.execPath,
        "install",
        "--no-env-file",
        "--ignore-scripts",
        "--registry",
        registry,
        "--frozen-lockfile",
      ],
      { cwd: root, stdout: "inherit", stderr: "inherit" },
    );
    if (await child.exited) throw new Error("Frozen installation failed");
    break;
  }
  default:
    throw new Error("Expected install or lock");
}
