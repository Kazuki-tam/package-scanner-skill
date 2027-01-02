# Contributing

Thanks for contributing to this repository.

## Goals

- Keep `pkscan` small, and its result never cleaner than it is
- Keep the skill easy to install with `npx skills add`
- Keep runtime behavior transparent and auditable
- Keep data handling conservative for public OSS usage

## Development principles

- Prefer Node.js standard library APIs over third-party packages, and add few crates
- Keep the helper small and readable
- Make outbound requests explicit and bounded by timeouts
- Do not read or transmit secrets, `.npmrc`, or environment files
- Treat `helper/src/` as the source of truth of the helper and commit every rebuilt file under `skills/package-scanner-cli/scripts/`
- `pnpm build` deletes existing `scripts/*.js` before `tsc` so removed TypeScript modules do not leave stale JavaScript behind
- Update docs whenever command behavior or data flow changes

## Local checks

Run these before opening a pull request that changes the helper or the skill:

```bash
cd helper
pnpm install
pnpm build
pnpm verify:artifacts
cd ..
npx skills add . --skill package-scanner-cli --list
node skills/package-scanner-cli/scripts/package_scanner.js --help
node skills/package-scanner-cli/scripts/package_scanner.js health
```

`pnpm verify:artifacts` rebuilds TypeScript and fails if generated files under `skills/package-scanner-cli/scripts/` are not committed (run `pnpm build` and commit the diff).

For changes of `pkscan`, which is written in Rust:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90
```

The last one runs the tests, and needs `rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4` once.

Use releases of crates that are at least 7 days old, and commit `Cargo.lock`.

## Changing request behavior

If a change affects what data is sent to PackageScanner:

- update `README.md`, which says what `pkscan` sends
- update `skills/package-scanner-cli/README.md`
- update `skills/package-scanner-cli/SKILL.md`
- update `skills/package-scanner-cli/reference.md`
- update `skills/package-scanner-cli/examples.md` (if user-facing examples or expected agent behavior change)
- update `SECURITY.md`

## Pull request notes

Please include:

- what changed
- why it changed
- how you tested it
- whether the data handling model changed

## Non-goals

- Adding hidden telemetry
- Adding broad filesystem collection
- Adding credentials support without a strong review and documentation update
