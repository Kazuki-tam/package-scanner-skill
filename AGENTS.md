# AGENTS.md

This file provides guidance to coding agents when working with code in this repository.

## Repository purpose

Public `skills` ecosystem repository that ships the `package-scanner-cli` skill. The skill lets coding agents call the public PackageScanner HTTP API (`https://www.package-scanner.dev/api`) to scan npm manifests/lockfiles, `composer.lock`, the files of Python (`uv.lock`, `poetry.lock`, `requirements.txt`) and the WP-CLI lists of WordPress plugins and themes, search for malware history, inspect registry metadata, and check vulnerabilities.

The repository also holds `package-scanner-cli`, a command line tool in Rust, under `cli/`. Its command is `pkscan`. It is to replace the TypeScript helper once it is released. Until then, the skill does not mention it.

## Dev environment

- Use Node 22.13 or later, which the pinned pnpm needs (TypeScript target is `ES2022`).
- Enable Corepack before installing so pnpm resolves to the pinned version in `package.json` (`packageManager: pnpm@11.11.0`):

  ```bash
  corepack enable
  pnpm install
  ```

- The built helper under `skills/package-scanner-cli/scripts/` is **committed** and ships to skill consumers — always keep it in sync with `src/` (see Architecture). Run `pnpm verify:artifacts` before pushing when `src/` changed.
- Consumer-facing surfaces that must stay aligned with behavior changes: `README.md`, `skills/package-scanner-cli/README.md`, `skills/package-scanner-cli/SKILL.md`, `skills/package-scanner-cli/reference.md`, `skills/package-scanner-cli/examples.md`, `SECURITY.md`.

## Common commands

Package manager is **pnpm 11.11** (see `packageManager` in `package.json`).

```bash
pnpm install           # install dev deps
pnpm build             # removes old scripts/*.js then tsc: src/*.ts -> skills/package-scanner-cli/scripts/*.js
pnpm verify:artifacts  # pnpm build then checks git status for scripts/ (committed output matches src)
pnpm typecheck         # tsc without emit
pnpm lint              # oxlint
pnpm lint:fix          # oxlint --fix
pnpm format            # oxfmt (write)
pnpm format:check      # oxfmt --check
pnpm test              # vitest run
pnpm test:coverage     # vitest run with coverage; fails below 90%
pnpm test:watch        # vitest (watch)
```

Run a single vitest test file or name:

```bash
pnpm vitest run path/to/file.test.ts
pnpm vitest run -t "test name pattern"
```

Exercise the built helper locally:

```bash
node skills/package-scanner-cli/scripts/package_scanner.js --help
node skills/package-scanner-cli/scripts/package_scanner.js health
npx skills add . --skill package-scanner-cli --list
```

### Command line tool (`cli/`)

```bash
cd cli
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90   # runs the tests
```

- At least 90% of the lines, functions and regions must be covered, as in CI. Once per machine: `rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4`.

- `files.rs` decides what is read and sent: only known file names, never a link to another name. `credentials.rs` does the same as `src/credentials.ts`, without regular expressions. Both read the cases in `tests/address-cases.json`; change them together, and the copies in the other two PackageScanner repositories as well.
- A result must never look cleaner than it is: a missing list, an ecosystem that was not checked or a count that does not add up is an error.
- Text from the service or a lockfile goes through `text.rs` before it is printed.
- Exit codes and the JSON output are a public contract: 0 passed, 1 findings, 2 not checked or not completely. Raise `SCHEMA_VERSION` when a field goes away or changes.
- Pick releases of crates that are at least 7 days old, and keep them few.

## Testing discipline

- Default pre-PR validation: `pnpm lint`, `pnpm format:check`, `pnpm typecheck`, `pnpm test`, `pnpm build`, `pnpm verify:artifacts`. Run **all** of these — there is no bundled `pnpm check` script.
- If you change TypeScript under `src/`, always re-run `pnpm build` and commit every generated file under `skills/package-scanner-cli/scripts/`; never hand-edit the built output.
- CI runs `pnpm test:coverage`, which fails when statements, branches, functions or lines of `src/` are covered below 90%. Run it when you change branching logic, error handling, the CLI dispatch table, or `createAnalyzePayload` validation rules.
- Prefer focused tests via `pnpm vitest run -t "<name>"` while iterating; add or update tests under `tests/` whenever public CLI behavior, validation rules, or outbound request shape change. Use the `contextOverrides` seam rather than network mocks.

## Pull requests

- Keep each PR focused on one user-visible change or one maintenance concern.
- Before opening a PR, run the Testing-discipline checklist above and also smoke-test the shipped artifact:

  ```bash
  node skills/package-scanner-cli/scripts/package_scanner.js --help
  node skills/package-scanner-cli/scripts/package_scanner.js health
  npx skills add . --skill package-scanner-cli --list
  ```

- Review the diff of `skills/package-scanner-cli/scripts/package_scanner.js` carefully and confirm it is generated **only** from the current `src/` changes (no stray diffs from a dirty local tree or a different tsc version).
- If the change alters request behavior / data sent to the API, update `README.md`, `skills/package-scanner-cli/README.md`, `skills/package-scanner-cli/SKILL.md`, `skills/package-scanner-cli/reference.md`, `skills/package-scanner-cli/examples.md` (if needed), and `SECURITY.md` in the same PR (see `CONTRIBUTING.md` → "Changing request behavior").
- In the PR description include: what changed, why, how it was tested, and whether the data-handling model changed.

## Architecture

Two-layer layout: **TypeScript source** lives outside the published skill; the **distributed artifact** lives inside it.

- `src/**/*.ts` — source of truth. CLI flow: `parseArgv` → `executeCommand` dispatches a command map (`health`, `search`, `metadata`, `vulnerabilities`, `report`, `analyze`) to `buildUrl` + `requestJson` (Node stdlib `http`/`https` only, no fetch/axios) and prints JSON via `printJson`. Public exports are re-exported from `src/package_scanner.ts` for tests and stability.
- `skills/package-scanner-cli/scripts/*.js` — **built output** of `tsc` (see `tsconfig.json` `rootDir`/`outDir`). Entry point is `package_scanner.js`. Commit all emitted files under `scripts/` whenever `src/` changes (per `CONTRIBUTING.md`).
- `skills/package-scanner-cli/{SKILL.md,README.md,examples.md,reference.md}` — the installable skill payload. `SKILL.md` frontmatter defines the skill's `name`/`description` used by consuming agents.

`executeCommand` accepts injected `readText` / `requestJson` / `writeStdout` via `contextOverrides` — this is the seam for unit tests (vitest). Keep that injection surface intact when adding commands.

Analyze-payload rules enforced in `createAnalyzePayload` (see `src/analyze_payload.ts`):

- Supported lockfiles only: `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`, `composer.lock`, `uv.lock`, `poetry.lock`, `requirements.txt`. `bun.lockb` is explicitly rejected.
- Manager is inferred from lockfile basename; can be overridden with `--manager`.
- `--composer-lock` takes a `composer.lock` next to an npm lockfile. `--manager composer` goes only with a `composer.lock`.
- `--python-lock` takes a file of Python next to an npm lockfile. `--manager uv`, `poetry` and `pip` go only with one. `removeCredentials` (`src/credentials.ts`) takes credentials out of addresses; keep that for `package.json` and every lockfile that is sent.
- `--wordpress-plugins` and `--wordpress-themes` take the lists of WP-CLI, and only under the names `wp-plugins.json` and `wp-themes.json`, so that no other file can be sent.
- `--install-size` needs an npm file.
- `--metadata-check` requires `--package-json`.

## Project conventions & guardrails

From `CONTRIBUTING.md` / `SECURITY.md` / `SKILL.md` — these shape what you can and cannot add:

- **Zero runtime dependencies of the helper.** Helper must use only Node.js stdlib. Do not introduce runtime packages; dev-only tools (oxlint, oxfmt, vitest, typescript, @types/node) are the only dependencies.
- **Never read or transmit** `.npmrc`, `auth.json`, auth tokens, env files, or registry credentials. Only operate on files explicitly passed via flags — no recursive workspace collection.
- All outbound requests must have explicit, bounded timeouts (default 120s via `--timeout`).
- `src/` is the source of truth; the built JS in `skills/.../scripts/` **must** be rebuilt and committed together.
- When changing request behavior / data sent to the API, update all of: `README.md`, `skills/package-scanner-cli/README.md`, `skills/package-scanner-cli/SKILL.md`, `skills/package-scanner-cli/reference.md`, `skills/package-scanner-cli/examples.md` (if needed), `SECURITY.md`.
- Lint/format ignore the built `skills/package-scanner-cli/scripts/` directory (see `.oxlintrc.json`, `.oxfmtrc.json`) — don't hand-edit files there.

## Style

- oxfmt: 2-space indent, LF, double quotes, semicolons, trailing commas, 100 col.
- TS: `strict: true`, target ES2022, CommonJS module (Node `require.main === module` entrypoint is used).
