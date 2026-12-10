import { defineConfig } from "vite";
import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
function localHttps() {
  const dir = mkdtempSync(join(tmpdir(), "unidone-local-tls-"));
  try {
    const cert = join(dir, "localhost.crt"),
      key = join(dir, "localhost.key");
    execFileSync(
      "openssl",
      [
        "req",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-days",
        "7",
        "-subj",
        "/CN=localhost",
        "-addext",
        "subjectAltName=DNS:localhost,IP:127.0.0.1",
        "-keyout",
        key,
        "-out",
        cert,
      ],
      { stdio: ["ignore", "ignore", "pipe"] },
    );
    return { cert: readFileSync(cert), key: readFileSync(key) };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
export default defineConfig(({ command }) => ({
  build: { target: "safari16.4" },
  server: {
    ...(command === "serve" ? { https: localHttps() } : {}),
    strictPort: true,
    proxy: Object.fromEntries(
      ["/api", "/oauth", "/.well-known", "/mcp"].map((path) => [
        path,
        { target: "http://127.0.0.1:3000", changeOrigin: false },
      ]),
    ),
  },
}));
