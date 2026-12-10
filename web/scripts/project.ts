import { readFile } from "node:fs/promises";
import { join } from "node:path";
import { checkEdges, lockedReleases, record } from "./registry";

export const root = join(import.meta.dir, "..");
export const manifestText = await readFile(join(root, "package.json"), "utf8");
const manifest = record(JSON.parse(manifestText));
if (manifest.packageManager !== "bun@" + Bun.version)
  throw new Error("Use " + String(manifest.packageManager));
const allowed = [
  "name",
  "type",
  "private",
  "license",
  "repository",
  "packageManager",
  "scripts",
  "dependencies",
  "devDependencies",
  "trustedDependencies",
];
if (
  Object.keys(manifest).some((key) => !allowed.includes(key)) ||
  JSON.stringify(manifest.trustedDependencies) !== "[]"
)
  throw new Error("Unsupported package source or install configuration");
checkEdges(manifest, true);
export const directVersions = new Map(
  Object.entries({
    ...record(manifest.dependencies ?? {}),
    ...record(manifest.devDependencies ?? {}),
  }),
);
export function readTree(lockText: string) {
  const lock = record(Bun.JSONC.parse(lockText));
  const tree = lockedReleases(lock);
  const workspace = record(record(lock.workspaces)[""]);
  if (
    Object.keys(workspace).some(
      (key) => !["name", "dependencies", "devDependencies"].includes(key),
    )
  )
    throw new Error("Unexpected root lockfile configuration");
  for (const group of ["dependencies", "devDependencies"]) {
    const declared = record(manifest[group] ?? {});
    const locked = record(workspace[group] ?? {});
    if (
      Object.keys(declared).length !== Object.keys(locked).length ||
      Object.entries(declared).some(
        ([name, version]) => locked[name] !== version,
      )
    )
      throw new Error(
        "Manifest changed. Review dependencies with just web-lock.",
      );
  }
  return tree;
}
