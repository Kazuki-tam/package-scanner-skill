# Contributing

Thanks for contributing to this repository.

## Goals

- Keep `pkscan` small, and its result never cleaner than it is
- Keep the skill short, and right for the `pkscan` it comes with
- Keep runtime behavior transparent and auditable
- Keep data handling conservative for public OSS usage

## Development principles

- Add few crates, and none to the npm package
- Make outbound requests explicit and bounded by timeouts
- Do not read or transmit secrets, `.npmrc`, or environment files
- Update docs whenever command behavior or data flow changes

## Local checks

Run these before opening a pull request:

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90
```

The last one runs the tests, and needs `rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4` once.

Use releases of crates that are at least 7 days old, and commit `Cargo.lock`.

`release.yml` builds `pkscan` for every system, and tries the installers and the npm package, when a pull request changes `release/`, `npm/` or the crates.

## Changing request behavior

If a change affects what data is sent to PackageScanner, update:

- `README.md`, which says what `pkscan` sends
- `skills/package-scanner-cli/SKILL.md` and `reference.md`
- `SECURITY.md`

## Releasing

1. Raise `version` in `Cargo.toml` with a pull request, and merge it.
2. Start the workflow `Release` on `main`. It refuses a version that was released.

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
