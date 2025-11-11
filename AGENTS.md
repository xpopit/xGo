# Repository Guidelines

## Project Structure & Module Organization
Organize all Rust crates under a single workspace `Cargo.toml` at the repository root. Place shared domain logic in `crates/core/src`, service adapters in `crates/adapters/src`, and user-facing binaries in `apps/` (for example `apps/xerp-server/src/main.rs`). Keep reusable fixtures in `assets/` and long-lived design notes in `docs/`. Write integration tests under `tests/` so they compile against the public API of each crate.

## Build, Test, and Development Commands
- `cargo check --all` validates the workspace quickly; run it before pushing to keep compile errors out of CI.
- `cargo fmt --all && cargo clippy --all-targets --all-features` enforces formatting and lint rules in one sweep.
- `cargo test --all -- --nocapture` executes the full integration and unit suite with visible logs.
- `cargo run --bin xerp-server` or `cargo run --bin xerp-cli -- <args>` launches the binaries located under `apps/`.

## Coding Style & Naming Conventions
Use Rust’s default four-space indentation and keep line length close to 100 characters. Follow `snake_case` for modules/functions, `UpperCamelCase` for types, and `SCREAMING_SNAKE_CASE` for constants. Prefer `mod.rs` fan-out files only when a module has more than one child; otherwise keep implementation inline for clarity. Always run `cargo fmt` before committing so diffs stay minimal, and let `cargo clippy` surface idiomatic improvements (e.g., `iter().any()` over manual loops).

## Testing Guidelines
Co-locate fast unit tests beside the code inside each crate using `#[cfg(test)]` modules, and put cross-crate scenarios in `tests/` with descriptive filenames such as `tests/invoice_sync.rs`. When adding a regression test, reference the issue number inside the test name or a short comment. Maintain high-level behaviour coverage by targeting at least one integration test per new external API and verify database-related tests with feature flags (`--features db`). Use `cargo test --package <crate>` for focused runs during development.

## Commit & Pull Request Guidelines
Write commit messages in the form `area: imperative summary` (e.g., `billing: add invoice export hook`) so `git log --oneline` remains scannable. Each pull request should describe the problem, the solution, and any follow-up tasks, plus link the tracking issue. Include screenshots or `curl` transcripts whenever the change affects HTTP responses or CLI output. Keep PRs small, ensure `cargo fmt`, `cargo clippy`, and `cargo test` all pass locally, and request a review before merging.

## Security & Configuration Tips
Store secrets in `.env.local` (never commit them) and document required variables in `docs/configuration.md`. When adding new services, place example configs under `config/` with safe defaults so CI can boot without secrets. Audit dependencies with `cargo deny check` before tagging a release and watch for `rustsec` advisories affecting the workspace.
