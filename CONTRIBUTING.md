# Contributing to Unidone

Thanks for your interest in Unidone! Bug reports, UX feedback, security reports, and focused pull requests are all welcome.

## Prerequisites

- **Rust** `1.100` (managed automatically via `rust-toolchain.toml`)
- **CMake**, **OpenSSL**, **Graphviz** (`acyclic` for module graph checks), and **[just](https://github.com/casey/just)**
- **Bun** `1.4.5` and **Node.js** `26.14.0` (for `web/`)
- **PostgreSQL 19** and a private S3-compatible bucket (or local mock S3 such as Moto/MinIO) for running the server and integration tests

## Setup

```sh
# 1. Install pinned Rust check tools and sqlx-cli
just tools
cargo install --locked sqlx-cli@0.9.1 --no-default-features --features postgres,rustls

# 2. Install frontend dependencies (uses the 7-day release-age lockfile verifier)
just web-install

# 3. Copy local env template and create the PostgreSQL database
cp -n .env.example .env
createdb unidone
sqlx migrate run
```

## Running Checks

Before opening a pull request, make sure the relevant checks pass:

```sh
# Rust: formatting, easy-peasy preset, Clippy, unit tests, doctests, rustdoc, module graph, cargo-deny
just check

# Frontend: Prettier, TypeScript, Oxlint, dependency-cruiser boundaries, tests, Vite build
just web-check
```

For integration tests against a dedicated database (`AUTH_TEST_DATABASE_URL`) and empty test bucket:

```sh
sqlx migrate run --database-url "$AUTH_TEST_DATABASE_URL"
cargo nextest run --locked --workspace --all-features --run-ignored ignored-only --test-threads 2
```

## Frontend Dependency Policy

`web/bunfig.toml` enforces a minimum 7-day npm release age, and `web/scripts/dependencies.ts` verifies the lockfile before installation. When updating frontend dependencies, run `just web-lock` rather than plain `bun install` and commit the updated lockfile.

## Pull Requests

- Keep PRs focused on a single bug fix or feature.
- Read [`GLOSSARY.md`](GLOSSARY.md) for domain terms and keep terminology consistent across code, API, and UI.
- Add or update tests covering observable behavior.
- Never report security vulnerabilities in public issues or PRs — see [`SECURITY.md`](SECURITY.md).

## License

By contributing to Unidone, you agree that your contributions will be licensed under the [MIT License](LICENSE).
