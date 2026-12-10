# Run all project checks.
check: lint test docs arch audit

# Install the pinned Cargo tools used by the checks.
tools:
    cargo install --locked easy-peasy-rust@1.100.1 cargo-deny@0.19.8
    @test "$(cargo modules --version 2>/dev/null)" = "cargo-modules 0.27.0" || cargo install --locked cargo-modules@0.27.0
    @cargo nextest --version 2>/dev/null | grep -q "^cargo-nextest 0\.9\.152 " || cargo install --locked cargo-nextest@0.9.152

# Check formatting, the easy-peasy-rust preset, and Clippy lints.
lint:
    cargo fmt --all -- --check
    cargo easy-peasy --check
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings

# Run the tests and doctests.
test:
    cargo nextest run --locked --workspace --all-features
    cargo test --locked --workspace --all-features --doc

# Build API documentation with warnings treated as errors.
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps

# Detect module dependency cycles and unlinked Rust source files.
arch:
    mkdir -p target
    cargo modules dependencies --lib --all-features --no-externs --no-fns --no-types --no-traits --no-owns > target/modules.dot
    acyclic -nv target/modules.dot
    cargo modules orphans --lib --all-features --cfg-test --deny

# Check locked dependencies against RustSec advisories and allowed licenses.
audit:
    cargo deny --locked --all-features check advisories licenses

# Resolve reviewed registry metadata into a new candidate frontend lockfile.
web-lock:
    cd web && bun --no-install scripts/dependencies.ts lock

# Admit the entire lockfile before restoring the frontend dependencies.
web-install:
    cd web && bun --no-install scripts/dependencies.ts install

# Run the same frontend checks locally and in CI.
web-check: web-install
    cd web && bun run check

# Start the frontend with /api proxied to the local Rust server.
web-dev: web-install
    cd web && bun run dev
