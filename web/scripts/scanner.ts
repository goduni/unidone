import { verifyLock } from "./verify";
import { join } from "node:path";
import { root, readTree } from "./project";
import { archiveUrl } from "./registry";

// Bun invokes this before restoring archives, including on a direct frozen install.
export const scanner: Bun.Security.Scanner = {
  version: "1",
  async scan({ packages }) {
    const text = await Bun.file(join(root, "bun.lock")).text();
    const tree = readTree(text);
    const expected = new Set(
      tree.map(({ name, version }) => name + "@" + version),
    );
    for (const { name, version, tarball } of packages) {
      if (
        !expected.has(name + "@" + version) ||
        tarball !== archiveUrl(name, version)
      )
        throw new Error(
          "Resolved package differs from reviewed lockfile: " +
            name +
            "@" +
            version,
        );
    }
    await verifyLock(tree);
    return [];
  },
};
