import { isDeepStrictEqual } from "node:util";
import { clock } from "./environment";
import { directVersions } from "./project";
import {
  audit,
  lockedReleases,
  metadataFor,
  record,
  release,
  upstream,
  type LockedRelease,
} from "./registry";
import { resolutionManifest, resolveMetadata } from "./resolver";

export async function verifyLock(tree: LockedRelease[]) {
  const grouped = Map.groupBy(tree, (item) => item.name);
  const names = [...grouped.keys()];
  const packuments = new Map<string, Record<string, unknown>>();
  const audited: Record<string, string[]> = Object.create(null);
  const hooks = new Set<string>();
  const direct = new Set<string>();
  const now = clock();
  for (let i = 0; i < names.length; i += 8) {
    await Promise.all(
      names.slice(i, i + 8).map(async (name) => {
        const metadata = await metadataFor(name);
        const versions: Record<string, unknown> = Object.create(null);
        const time: Record<string, unknown> = Object.create(null);
        for (const entry of grouped.get(name) ?? []) {
          const pkg = release(name, entry.version, metadata, now);
          const id = name + "@" + entry.version;
          if (
            (entry.source && entry.source !== pkg.tarball) ||
            entry.integrity !== pkg.integrity
          )
            throw new Error("Lockfile differs from registry: " + id);
          // Bun may omit an unavailable optional version with a warning. Check
          // its presence even when the current host would skip its archive.
          for (const [dependency, range] of Object.entries(
            record(pkg.manifest.optionalDependencies ?? {}),
          )) {
            if (
              typeof range !== "string" ||
              !grouped
                .get(dependency)
                ?.some((node) => Bun.semver.satisfies(node.version, range))
            )
              throw new Error(
                "Missing optional dependency in locked graph: " +
                  id +
                  " requires " +
                  dependency +
                  "@" +
                  String(range),
              );
          }
          versions[entry.version] = resolutionManifest(
            pkg.manifest,
            pkg.tarball,
            pkg.integrity,
          );
          time[entry.version] = record(metadata.time)[entry.version];
          if (directVersions.get(name) === entry.version)
            direct.add(id + "  " + upstream(pkg.manifest));
          const scripts = record(pkg.manifest.scripts ?? {});
          for (const hook of [
            "preinstall",
            "install",
            "postinstall",
            "prepare",
          ]) {
            if (scripts[hook]) hooks.add(id + " " + hook);
          }
        }
        audited[name] = Object.keys(versions);
        packuments.set(name, {
          name,
          versions,
          time,
          "dist-tags": metadata["dist-tags"],
        });
      }),
    );
  }
  await audit(audited);

  // Replay resolution from registry manifests for precisely the admitted
  // versions. Bun normalizes edges, optional peers, bins, OS/CPU and libc.
  const canonical = await resolveMetadata((name) => {
    const pkg = packuments.get(name);
    if (!pkg) throw new Error("Missing dependency in locked graph: " + name);
    return pkg;
  });
  const expected = new Map(
    lockedReleases(record(Bun.JSONC.parse(canonical))).map((entry) => [
      entry.key,
      entry,
    ]),
  );
  for (const actual of tree) {
    const node = expected.get(actual.key);
    if (
      !node ||
      actual.version !== node.version ||
      !isDeepStrictEqual(actual.attributes, node.attributes)
    )
      throw new Error("Lockfile graph differs from registry for " + actual.key);
    expected.delete(actual.key);
  }
  if (expected.size)
    throw new Error(
      "Incomplete lockfile graph: " + [...expected.keys()].join(", "),
    );
  console.log(
    "Admitted " +
      tree.length +
      " registry entries. Direct upstream repositories:\n" +
      [...direct].sort().join("\n"),
  );
  console.log("Disabled lifecycle hooks:", [...hooks].sort());
}
