/** @satisfies {import("dependency-cruiser").IConfiguration} */
export default {
  forbidden: [
    { name: "cycles", severity: "error", from: {}, to: { circular: true } },
    {
      name: "runtime-local-imports",
      severity: "error",
      from: { path: "^src/" },
      to: {
        dependencyTypes: ["local", "localmodule"],
        pathNot: "^src/(app/|shared/|features/[^/]+/)",
      },
    },
    {
      name: "unresolved",
      severity: "error",
      from: {},
      to: { couldNotResolve: true },
    },
    {
      name: "shared-is-independent",
      severity: "error",
      from: { path: "^src/shared/" },
      to: { path: "^src/(app|features)/" },
    },
    {
      name: "features-cannot-use-app",
      severity: "error",
      from: { path: "^src/features/" },
      to: { path: "^src/app/" },
    },
    {
      name: "features-cannot-use-peers",
      severity: "error",
      from: { path: "^src/features/([^/]+)/" },
      to: { path: "^src/features/", pathNot: "^src/features/$1/" },
    },
    {
      name: "feature-public-interface",
      severity: "error",
      from: { pathNot: "^src/features/" },
      to: {
        path: "^src/features/",
        pathNot: "^src/features/[^/]+/index\\.tsx?$",
      },
    },
  ],
  options: {
    tsConfig: { fileName: "tsconfig.json" },
    tsPreCompilationDeps: true,
    doNotFollow: { path: "node_modules" },
    enhancedResolveOptions: {
      extensions: [".ts", ".tsx", ".js", ".json", ".css"],
    },
  },
};
