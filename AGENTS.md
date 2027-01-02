# AGENTS.md

This file provides guidance to coding agents when working with code in this repository.

## Repository purpose

This repository holds two ways to use the public PackageScanner HTTP API (`https://www.package-scanner.dev/api`) from a shell:

- `pkscan`, a command line tool in Rust for people and CI. The package is called `package-scanner-cli`.
- `package-scanner-cli`, a skill for coding agents, installed with `npx skills add`.

```text
Cargo.toml, src/, tests/     pkscan
skills/package-scanner-cli/  The skill, as agents install it. Keep its name and place, which installed copies update from
helper/                      The Node.js helper of the skill, in TypeScript
```

`helper/` and `skills/package-scanner-cli/scripts/` go away together, in the release of `pkscan` that the skill can rely on. Until then, the skill must not mention `pkscan`, because nobody can install it, and the helper must keep working: an update of an installed skill takes what is on `main`. Add no features to the helper.

Consumer-facing files that must stay aligned with behavior: `README.md` (pkscan), `SECURITY.md`, and `README.md`, `SKILL.md`, `reference.md` and `examples.md` in `skills/package-scanner-cli/`.

## pkscan

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90   # runs the tests
cargo test <name>                                                                       # one test
```

- At least 90% of the lines, functions and regions must be covered, as in CI. Once per machine: `rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4`.
- `files.rs` decides what is read and sent: only known file names, never a link to a file that could not be sent itself. What is found and not scanned goes to `skipped`, which is a gap.
- `credentials.rs` does the same as `helper/src/credentials.ts`, without regular expressions. Both read the cases in `tests/address-cases.json`; change them together, and the copies in the other two PackageScanner repositories as well.
- `scopes.rs` knows the private names, as the service does. `check` never sends one.
- A result must never look cleaner than it is: a missing list, an ecosystem that was not checked or a count that does not add up is an error.
- Text from the service or a lockfile goes through `text.rs`, and all output through `output.rs`.
- Exit codes and the JSON output are a public contract: 0 passed, 1 findings, 2 not checked or not completely. Raise `SCHEMA_VERSION` when a field goes away or changes.
- Pick releases of crates that are at least 7 days old, and keep them few.
- The tests need no network: `tests/cli.rs` runs the program against a server on the same machine. `live-check.yml` runs it against the real service, which notices when that answers in another way.

## The skill and its helper

Use Node 22.13 or later, and the pnpm that `helper/package.json` pins (`corepack enable`). Run these in `helper/`:

```bash
pnpm install
pnpm lint
pnpm format:check
pnpm typecheck
pnpm test:coverage     # fails below 90%
pnpm vitest run -t "test name pattern"
pnpm verify:artifacts  # builds, and fails when the committed scripts differ
```

- `helper/src/**/*.ts` is the source of truth. `tsc` compiles it to `skills/package-scanner-cli/scripts/*.js`, which is committed, because it ships to people who install the skill. Never edit that by hand, and commit every generated file together with the change.
- CLI flow: `parseArgv` → `executeCommand` dispatches a command map (`health`, `search`, `metadata`, `vulnerabilities`, `report`, `analyze`) to `buildUrl` + `requestJson` (Node stdlib `http`/`https` only) and prints JSON via `printJson`.
- `executeCommand` accepts injected `readText` / `requestJson` / `writeStdout` via `contextOverrides`, which the unit tests use rather than network mocks.
- The helper has zero runtime dependencies.

Analyze-payload rules enforced in `createAnalyzePayload` (see `helper/src/analyze_payload.ts`):

- Supported lockfiles only: `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `composer.lock`, `uv.lock`, `poetry.lock`, `requirements.txt`. `bun.lockb` is explicitly rejected.
- Manager is inferred from lockfile basename; can be overridden with `--manager`.
- `--composer-lock` takes a `composer.lock` next to an npm lockfile. `--manager composer` goes only with a `composer.lock`.
- `--python-lock` takes a file of Python next to an npm lockfile. `--manager uv`, `poetry` and `pip` go only with one. `removeCredentials` (`helper/src/credentials.ts`) takes credentials out of addresses; keep that for `package.json` and every lockfile that is sent.
- `--wordpress-plugins` and `--wordpress-themes` take the lists of WP-CLI, and only under the names `wp-plugins.json` and `wp-themes.json`, so that no other file can be sent.
- `--install-size` needs an npm file.
- `--metadata-check` requires `--package-json`.

## Guardrails

From `CONTRIBUTING.md` / `SECURITY.md` / `SKILL.md`. They shape what you can and cannot add:

- **Never read or transmit** `.npmrc`, `auth.json`, auth tokens, env files, or registry credentials. No recursive collection of files.
- All outbound requests must have explicit, bounded timeouts (default 120s via `--timeout`).
- When you change what is sent to the API, update all consumer-facing files above in the same PR.

## Pull requests

- Keep each PR focused on one user-visible change or one maintenance concern.
- Run the checks of the part you changed, and for the skill also `npx skills add . --skill package-scanner-cli --list` and `node skills/package-scanner-cli/scripts/package_scanner.js --help` from the root.
- In the PR description include: what changed, why, how it was tested, and whether the data-handling model changed.

## Style

- Rust: `rustfmt`, edition 2024, no `unsafe`.
- TypeScript: oxfmt (2-space indent, double quotes, semicolons, trailing commas, 100 columns), `strict: true`, target ES2022, CommonJS.
