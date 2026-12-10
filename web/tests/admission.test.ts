import { expect, test } from "bun:test";
import { createHash } from "node:crypto";
import {
  cp,
  mkdtemp,
  mkdir,
  readdir,
  readFile,
  rm,
  writeFile,
} from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

const web = resolve(import.meta.dir, "..");
const now = Date.UTC(2024, 10, 28);
const cutoff = now - 604800_000;
const version = "1.0.0";
const child = "native-fixture";
const direct = "direct-fixture";
const deps = { [direct]: version };
const optionalDependencies = { [child]: "^1.0.0" };
const os = process.platform === "win32" ? "linux" : "win32";
const hook =
  "node -e \"require('node:fs').writeFileSync(process.env.FIXTURE_MARKER,'ran')\"";
const pkg = {
  name: direct,
  version,
  optionalDependencies,
  scripts: { install: hook },
};
async function archive(description: string) {
  return new Bun.Archive(
    { "package/package.json": JSON.stringify({ ...pkg, description }) },
    { compress: "gzip" },
  ).bytes();
}
const goodBytes = await archive("original");
const alteredBytes = await archive("changed");
const integrity =
  "sha512-" + createHash("sha512").update(goodBytes).digest("base64");
function entry(name: string, origin: string) {
  return {
    name,
    version,
    dist: {
      tarball: origin + "/" + name + "/-/" + name + "-" + version + ".tgz",
      integrity,
    },
    repository: { type: "git", url: "https://example.org/team/" + name },
    dependencies: {} as Record<string, string>,
  };
}
function fixture(origin: string) {
  const root = { name: "fixture", dependencies: deps, devDependencies: {} };
  const packages = {
    [direct]: {
      ...entry(direct, origin),
      optionalDependencies,
      scripts: pkg.scripts,
    },
    [child]: { ...entry(child, origin), os: [os] },
  };
  const metadata = Object.fromEntries(
    Object.entries(packages).map(([name, m]) => [
      name,
      {
        name,
        "dist-tags": { latest: version },
        time: { [version]: new Date(cutoff).toISOString() } as Record<
          string,
          string
        >,
        versions: { [version]: m } as Record<string, ReturnType<typeof entry>>,
      },
    ]),
  );
  const edges: Record<string, unknown> = {
    optionalDependencies,
    hasInstallScript: true,
  };
  const platform: Record<string, unknown> = { os };
  const lock = {
    lockfileVersion: 2,
    configVersion: 1,
    workspaces: { "": root },
    trustedDependencies: [],
    packages: {
      [direct]: [direct + "@" + version, "", edges, integrity],
      [child]: [child + "@" + version, "", platform, integrity],
    },
  };
  return {
    root,
    metadata,
    advisories: {} as Record<string, unknown>,
    lock,
    edges,
    platform,
    bytes: goodBytes,
  };
}
type Fixture = ReturnType<typeof fixture>;

// Copy the actual entry point, Bun configuration and scanner. Only the registry
// address and clock differ from production. Bun itself requests the archive.
async function run(
  change: (data: Fixture) => void,
  command: "install" | "lock" = "install",
) {
  const archives: string[] = [];
  const audited: string[][] = [];
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: 0,
    async fetch(request) {
      const path = decodeURIComponent(new URL(request.url).pathname.slice(1));
      if (path.endsWith(".tgz")) {
        archives.push(path);
        return new Response(data.bytes);
      }
      if (
        request.method === "POST" &&
        path === "-/npm/v1/security/advisories/bulk"
      ) {
        audited.push(Object.keys(await request.json()).sort());
        return Response.json(data.advisories);
      }
      const m = data.metadata[path];
      return m
        ? Response.json(m)
        : new Response("Unknown package", { status: 404 });
    },
  });
  const data = fixture(server.url.origin);
  change(data);
  const dir = await mkdtemp(join(tmpdir(), "unidone-admission-"));
  const project = join(dir, "web");
  const cache = join(dir, "cache");
  try {
    await mkdir(project);
    await mkdir(cache);
    await cp(join(web, "scripts"), join(project, "scripts"), {
      recursive: true,
    });
    await cp(join(web, "bunfig.toml"), join(project, "bunfig.toml"));
    await cp(join(web, "../justfile"), join(dir, "justfile"));
    await writeFile(
      join(project, "scripts/environment.ts"),
      "export const registry = " +
        JSON.stringify(server.url.origin) +
        "; export const clock = () => " +
        now +
        ";",
    );
    await writeFile(
      join(project, "package.json"),
      JSON.stringify({
        ...data.root,
        packageManager: "bun@" + Bun.version,
        trustedDependencies: [],
      }),
    );
    const originalLock = JSON.stringify(data.lock);
    await writeFile(join(project, "bun.lock"), originalLock);
    const marker = join(dir, "hook-ran");
    const process_ = Bun.spawn(["just", "web-" + command], {
      cwd: dir,
      env: {
        ...process.env,
        BUN_INSTALL_CACHE_DIR: cache,
        FIXTURE_MARKER: marker,
      },
      stdout: "pipe",
      stderr: "pipe",
    });
    const [code, out, err] = await Promise.all([
      process_.exited,
      new Response(process_.stdout).text(),
      new Response(process_.stderr).text(),
    ]);
    return {
      code,
      output: out + err,
      archives,
      audited,
      cacheEntries: await readdir(cache),
      hookRan: await Bun.file(marker).exists(),
      lockUnchanged:
        (await readFile(join(project, "bun.lock"), "utf8")) === originalLock,
    };
  } finally {
    server.stop(true);
    await rm(dir, { recursive: true, force: true });
  }
}
test("production install scans even the other platform at exactly seven days", async () => {
  const r = await run(() => {});
  expect(r.code, r.output).toBe(0);
  expect(r.audited).toContainEqual([direct, child]);
  expect(r.archives).toEqual([direct + "/-/direct-fixture-1.0.0.tgz"]);
  expect(r.hookRan).toBe(false);
});
const tests: Array<[string, (f: Fixture) => void, RegExp]> = [
  [
    "young transitive release",
    (f) => {
      f.metadata[child]!.time[version] = new Date(cutoff + 1000).toISOString();
    },
    /seven days/,
  ],
  [
    "missing time",
    (f) => {
      delete f.metadata[child]!.time[version];
    },
    /date/,
  ],
  [
    "non-registry source",
    (f) => {
      f.metadata[child]!.versions[version]!.dist.tarball =
        "https://example.invalid/file";
    },
    /tarball source/,
  ],
  [
    "unreviewable direct repository",
    (f) => {
      f.metadata[direct]!.versions[version]!.repository.url = "";
    },
    /repository/i,
  ],
  [
    "digest differs",
    (f) => {
      f.metadata[child]!.versions[version]!.dist.integrity =
        "sha512-" + "B".repeat(86) + "==";
    },
    /differs from registry/,
  ],
  [
    "known advisory",
    (f) => {
      f.advisories[child] = [{ id: 1 }];
    },
    /advisory check failed/,
  ],
  [
    "incorrect dependency range",
    (f) => {
      f.edges.optionalDependencies = { [child]: "*" };
    },
    /graph/i,
  ],
  [
    "omitted optional edge",
    (f) => {
      delete f.edges.optionalDependencies;
    },
    /graph/i,
  ],
  [
    "omitted optional platform package",
    (f) => {
      Reflect.deleteProperty(f.lock.packages, child);
    },
    /missing optional dependency/i,
  ],
  [
    "incorrect platform",
    (f) => {
      f.platform.os = "android";
    },
    /graph/i,
  ],
];
for (const [label, change, reason] of tests)
  test("zero archive requests: " + label, async () => {
    const r = await run(change);
    expect(r.code).not.toBe(0);
    expect(r.output).toMatch(reason);
    expect(r.archives).toEqual([]);
    expect(r.hookRan).toBe(false);
  });
test("modified bytes fail integrity and leave no lifecycle marker", async () => {
  const r = await run((f) => {
    f.bytes = alteredBytes;
  });
  expect(r.code).not.toBe(0);
  expect(r.output).toMatch(/integrity check|IntegrityCheckFailed/i);
  expect(r.archives).toHaveLength(1);
  expect(r.hookRan).toBe(false);
});
test("lock review prints upstream and exact direct version", async () => {
  const r = await run(() => {}, "lock");
  expect(r.code, r.output).toBe(0);
  expect(r.output).toContain(direct + "@" + version);
  expect(r.output).toContain("https://example.org/team/" + direct);
  expect(r.archives).toEqual([]);
  expect(r.cacheEntries).toEqual([]);
});
test("lock review retains the previous lock when the upstream is invalid", async () => {
  const r = await run((f) => {
    f.metadata[direct]!.versions[version]!.repository.url = "unknown";
  }, "lock");
  expect(r.code).not.toBe(0);
  expect(r.output).toContain(
    direct + "@" + version + ": missing or invalid upstream",
  );
  expect(r.lockUnchanged).toBe(true);
  expect(r.archives).toEqual([]);
});
function addVersion(f: Fixture, candidate: string) {
  const m = f.metadata[child]!;
  const original = m.versions[version]!;
  const release = {
    ...original,
    version: candidate,
    dist: {
      ...original.dist,
      tarball: original.dist.tarball.replaceAll(version, candidate),
    },
  };
  m.versions[candidate] = release;
  m.time[candidate] = new Date(cutoff).toISOString();
  return release;
}
test("lock selects the eligible release when the latest is young and a historical release lacks a date", async () => {
  const r = await run((f) => {
    const m = f.metadata[child]!;
    addVersion(f, "1.1.0");
    m.time["1.1.0"] = new Date(cutoff + 1000).toISOString();
    m["dist-tags"].latest = "1.1.0";
    addVersion(f, "0.9.0");
    delete m.time["0.9.0"];
  }, "lock");
  expect(r.code, r.output).toBe(0);
  expect(r.archives).toEqual([]);
  expect(r.audited).toContainEqual([direct, child]);
});
for (const defect of ["date", "source", "edge"] as const)
  test("resolution reports selected invalid release: " + defect, async () => {
    const r = await run((f) => {
      const m = f.metadata[child]!;
      const bad = "1.1.0";
      const candidate = addVersion(f, bad);
      m["dist-tags"].latest = bad;
      if (defect === "date") delete m.time[bad];
      if (defect === "source")
        candidate.dist.tarball = "https://example.invalid/other";
      if (defect === "edge")
        candidate.dependencies = { other: "file:../other" };
    }, "lock");
    expect(r.code, r.output).not.toBe(0);
    expect(r.output).toContain(child + "@1.1.0");
    expect(r.output).toMatch(
      {
        date: /publication date/,
        source: /tarball source/,
        edge: /registry version for other/,
      }[defect],
    );
    expect(r.lockUnchanged).toBe(true);
    expect(r.archives).toEqual([]);
  });
