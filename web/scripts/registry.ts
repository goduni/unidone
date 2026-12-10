// The admission check runs before node_modules exists. Only runtime built-ins belong here.
import { registry } from "./environment";
export { registry } from "./environment";
export const week = 604800 * 1000;
const namePattern = /^(?:@[a-z0-9._-]+\/)?[a-z0-9][a-z0-9._-]*$/;
const versionPattern = /^\d+\.\d+\.\d+(?:-[\w.-]+)?(?:\+[\w.-]+)?$/;
const rangePattern = /^(?:[~^<>= ]*(?:v?\d|[xX*]))[0-9a-zA-Z.*+~^<>=| -]*$/;
const sha512 = /^sha512-[A-Za-z0-9+/]{86}==$/;

export function record(value: unknown): Record<string, unknown> {
  if (!value || typeof value !== "object" || Array.isArray(value))
    throw new Error("Expected a registry or lockfile object");
  return value as Record<string, unknown>;
}

export function packageName(name: string) {
  if (
    !namePattern.test(name) ||
    name.startsWith("@./") ||
    name.startsWith("@../")
  )
    throw new Error("Invalid npm package name: " + name);
  return name;
}

export function checkEdges(manifest: Record<string, unknown>, exact = false) {
  for (const group of [
    "dependencies",
    "optionalDependencies",
    "peerDependencies",
    ...(exact ? ["devDependencies"] : []),
  ]) {
    for (const [name, range] of Object.entries(record(manifest[group] ?? {}))) {
      packageName(name);
      if (
        typeof range !== "string" ||
        !(exact ? versionPattern : rangePattern).test(range)
      )
        throw new Error(
          "Expected registry version for " + name + ": " + String(range),
        );
    }
  }
}

export function archiveUrl(name: string, version: string) {
  return (
    registry +
    "/" +
    name +
    "/-/" +
    name.split("/").at(-1) +
    "-" +
    version +
    ".tgz"
  );
}

export function release(
  name: string,
  version: string,
  metadata: Record<string, unknown>,
  now: number,
) {
  packageName(name);
  const published = record(metadata.time ?? {})[version];
  const date = typeof published === "string" ? Date.parse(published) : NaN;
  if (!Number.isFinite(date))
    throw new Error(
      name + "@" + version + ": missing or invalid publication date",
    );
  if (date > now - week)
    throw new Error(name + "@" + version + ": under seven days old");
  const manifest = record(record(metadata.versions)[version]);
  if (
    !versionPattern.test(version) ||
    manifest.name !== name ||
    manifest.version !== version ||
    manifest.deprecated
  )
    throw new Error(
      "Unavailable or deprecated release: " + name + "@" + version,
    );
  checkEdges(manifest);
  if (
    [manifest.bundledDependencies, manifest.bundleDependencies].some(
      (value) => value === true || (Array.isArray(value) && value.length > 0),
    )
  )
    throw new Error("Bundled dependency outside the lockfile: " + name);
  const dist = record(manifest.dist);
  const tarball = archiveUrl(name, version);
  if (
    dist.tarball !== tarball ||
    typeof dist.integrity !== "string" ||
    !sha512.test(dist.integrity)
  )
    throw new Error(
      "Unexpected tarball source or integrity: " + name + "@" + version,
    );
  return { manifest, tarball, integrity: dist.integrity };
}

export async function jsonRequest(url: string, options: RequestInit = {}) {
  const response = await fetch(url, {
    ...options,
    redirect: "error",
    signal: AbortSignal.timeout(60000),
  });
  if (!response.ok)
    throw new Error("Registry returned " + response.status + " for " + url);
  return record(await response.json());
}

export async function metadataFor(name: string) {
  return jsonRequest(registry + "/" + packageName(name));
}

export type LockedRelease = {
  key: string;
  attributes: Record<string, unknown>;
  name: string;
  version: string;
  integrity: string;
  source: string;
};

export function lockedReleases(lock: Record<string, unknown>): LockedRelease[] {
  const allowed = [
    "lockfileVersion",
    "configVersion",
    "workspaces",
    "packages",
    "trustedDependencies",
  ];
  if (
    Object.keys(lock).some((key) => !allowed.includes(key)) ||
    lock.lockfileVersion !== 2 ||
    lock.configVersion !== 1 ||
    JSON.stringify(lock.trustedDependencies) !== "[]" ||
    JSON.stringify(Object.keys(record(lock.workspaces))) !== '[""]'
  )
    throw new Error("Unsupported lockfile structure");
  const packages = Object.entries(record(lock.packages));
  if (!packages.length) throw new Error("Empty package tree");
  return packages.map(([key, entry]) => {
    if (!Array.isArray(entry) || entry.length !== 4)
      throw new Error("Expected a registry entry: " + key);
    const [id, source, edges, integrity] = entry as unknown[];
    if (
      typeof id !== "string" ||
      typeof source !== "string" ||
      typeof integrity !== "string"
    )
      throw new Error("Malformed lockfile entry: " + key);
    const separator = id.lastIndexOf("@");
    const name = packageName(id.slice(0, separator));
    const version = id.slice(separator + 1);
    if (
      key
        .split("/")
        .some(
          (segment) =>
            !segment ||
            segment === "." ||
            segment === ".." ||
            !/^@?[a-z0-9._-]+$/.test(segment),
        ) ||
      !versionPattern.test(version) ||
      !sha512.test(integrity) ||
      !(key === name || key.endsWith("/" + name))
    )
      throw new Error("Invalid locked registry package: " + key);
    const attributes = record(edges);
    checkEdges(attributes);
    return { key, name, version, integrity, source, attributes };
  });
}

export async function audit(versions: Record<string, string[]>) {
  const report = await jsonRequest(
    registry + "/-/npm/v1/security/advisories/bulk",
    {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(versions),
    },
  );
  if (Object.keys(report).length)
    throw new Error(
      "Registry advisory check failed: " + JSON.stringify(report),
    );
}

export function upstream(manifest: Record<string, unknown>) {
  const repo = manifest.repository;
  const url =
    repo && typeof repo === "object" && "url" in repo ? repo.url : repo;
  if (typeof url === "string" && !/[\p{Cc}\s]/u.test(url)) {
    const remote = URL.parse(url);
    if (
      remote?.hostname &&
      remote.pathname.length > 1 &&
      /^(?:git\+)?(?:https?|ssh|git):$/.test(remote.protocol)
    )
      return url;
    // npm also accepts hosted shorthands and Git's SSH syntax.
    if (
      /^(?:(?:github|bitbucket|gitlab):)?[\w.-]+\/[\w./-]+$/.test(url) ||
      /^git@[\w.-]+:[\w./-]+$/.test(url)
    )
      return url;
  }
  throw new Error(
    String(manifest.name) +
      "@" +
      String(manifest.version) +
      ": missing or invalid upstream repository",
  );
}
