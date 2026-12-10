import { mkdtemp, readFile, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { clock } from "./environment";
import {
  archiveUrl,
  metadataFor,
  packageName,
  record,
  release,
  week,
} from "./registry";
import { directVersions, manifestText } from "./project";

type Packument = Record<string, unknown>;
export function resolutionManifest(
  manifest: Packument,
  tarball: string,
  integrity: string,
) {
  const {
    name,
    version,
    dependencies,
    optionalDependencies,
    peerDependencies,
    peerDependenciesMeta,
    os,
    cpu,
    libc,
    bin,
    scripts,
  } = manifest;
  return {
    name,
    version,
    dist: { tarball, integrity },
    dependencies,
    optionalDependencies,
    peerDependencies,
    peerDependenciesMeta,
    os,
    cpu,
    libc,
    bin,
    scripts,
  };
}

// Use the pinned package manager for resolution and for the platform and peer
// encodings in its text lockfile. This endpoint serves only packuments.
export async function resolveMetadata(
  read: (name: string) => Promise<Packument> | Packument,
) {
  const dir = await mkdtemp(join(tmpdir(), "unidone-lock-"));
  let registryFailure: Error | undefined;
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    idleTimeout: 60,
    async fetch(request) {
      try {
        const name = packageName(
          decodeURIComponent(new URL(request.url).pathname.slice(1)),
        );
        return Response.json(await read(name));
      } catch (error) {
        registryFailure ??=
          error instanceof Error ? error : new Error(String(error));
        return new Response("Missing resolution metadata", { status: 404 });
      }
    },
  });
  try {
    await writeFile(join(dir, "package.json"), manifestText);
    const child = Bun.spawn(
      [
        process.execPath,
        "install",
        "--no-env-file",
        "--lockfile-only",
        "--ignore-scripts",
        "--minimum-release-age",
        "604800",
        "--registry",
        server.url.origin,
      ],
      {
        cwd: dir,
        env: { ...process.env, BUN_INSTALL_CACHE_DIR: join(dir, "cache") },
        stdout: "pipe",
        stderr: "pipe",
      },
    );
    const [code, out, err] = await Promise.all([
      child.exited,
      new Response(child.stdout).text(),
      new Response(child.stderr).text(),
    ]);
    if (registryFailure) throw registryFailure;
    if (code) throw new Error("Bun resolution failed: " + out + err);
    return await readFile(join(dir, "bun.lock"), "utf8");
  } finally {
    server.stop(true);
    await rm(dir, { recursive: true, force: true });
  }
}

export async function resolveCandidates() {
  const rejected = new Map<string, Error>();
  const now = clock();
  const lockText = await resolveMetadata(async (name) => {
    const raw = await metadataFor(name);
    const versions: Packument = Object.create(null);
    const time: Packument = Object.create(null);
    const dates = record(raw.time ?? {});
    for (const version of Object.keys(record(raw.versions))) {
      const id = name + "@" + version;
      const published = dates[version];
      const date = typeof published === "string" ? Date.parse(published) : NaN;
      if (Number.isFinite(date)) {
        if (date > now - week) {
          if (directVersions.get(name) === version)
            throw new Error(id + ": under seven days old");
          continue;
        }
        time[version] = published;
      }
      try {
        const pkg = release(name, version, raw, now);
        versions[version] = resolutionManifest(
          pkg.manifest,
          pkg.tarball,
          pkg.integrity,
        );
      } catch (cause) {
        const error = new Error(id + ": " + String(cause), { cause });
        if (directVersions.get(name) === version) throw error;
        // Keep the version selectable, without exposing rejected dependency
        // sources to Bun. If selected, its original error invalidates the lock.
        rejected.set(id, error);
        versions[version] = {
          name,
          version,
          dist: { tarball: archiveUrl(name, version) },
        };
      }
    }
    return { name, time, versions, "dist-tags": raw["dist-tags"] };
  });
  for (const entry of Object.values(
    record(record(Bun.JSONC.parse(lockText)).packages),
  )) {
    if (Array.isArray(entry)) {
      const error = rejected.get(entry[0]);
      if (error) throw error;
    }
  }
  return lockText;
}
