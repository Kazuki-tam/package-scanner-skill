# AGENTS.md

This file provides guidance to coding agents when working with code in this repository.

## Repository purpose

This repository holds `pkscan`, a command line tool in Rust for people, CI and coding agents that uses the public PackageScanner HTTP API (`https://www.package-scanner.dev/api`), and the skill `package-scanner-cli`, which tells agents how to use it.

```text
Cargo.toml, src/, tests/     pkscan. The crate is called package-scanner-cli
skills/package-scanner-cli/  The skill. Keep its name and place, which installed copies update from
release/                     The installers, and package.sh, which puts the files of a release together
```

Consumer-facing files that must stay aligned with behavior: `README.md`, `SECURITY.md`, and `SKILL.md` and `reference.md` in `skills/package-scanner-cli/`.

## pkscan

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo llvm-cov --fail-under-lines 90 --fail-under-functions 90 --fail-under-regions 90   # runs the tests
cargo test <name>                                                                       # one test
```

- At least 90% of the lines, functions and regions must be covered, as in CI. Once per machine: `rustup component add llvm-tools` and `cargo install --locked cargo-llvm-cov@0.9.4`.
- `files.rs` decides what is read and sent: only known file names, never a link to a file that could not be sent itself. What is found and not scanned goes to `skipped`, which is a gap.
- `credentials.rs` does the same as `credentials.ts` in the other two PackageScanner repositories, without regular expressions. Change them together. `tests/address-cases.json` has the cases.
- `skill.rs` holds the files of the skill in the program. A new file of the skill has to be added there.
- `scopes.rs` knows the private names, as the service does. `check` never sends one.
- `account.rs` holds the login, which the commands for teams need. Without one, they send nothing and end with exit code 3. The refresh token is only ever in the keychain of the system, and no file, output or message may hold a token. Each use replaces it, under the lock of `account/lock.rs`, because the service ends all logins of the person, on all computers, when a used one comes again after 30 seconds, or is revoked. So a lost answer is asked for again at once, and a login that is replaced is not revoked.
- The login and the API for teams (`/api/mcp/teams/v1`) go to the service alone: these commands refuse `--base-url`. Never add another way to change the server, such as an environment variable. To try them, use the tests in `account/tests.rs`, which take a server and a keychain of their own.
- `account/page.rs` is what the browser shows after a login. It loads nothing and runs no script, and holds no value from the address. Its pictures are those of the sign-in page of the service (`TerminalPair` in npm-malicious-checker), with the colours filled in.
- `scan --save` counts as a scan before the merge unless `--main` is given, and shows the project and the account before it sends a file. It saves only in a project that `--project` or the file of the directory itself names, and with `--main` no scan with a gap, because nobody could see it in the project. When the service could not save, the result is shown, and the exit code is never 0.
- `report.rs` judges a report, for `scan` and for `status` alike.
- A `.package-scanner.json` above the project is read only when it belongs to the owner of the project or to root. One that anybody could leave there would keep packages from being checked.
- A result must never look cleaner than it is: a missing list, an ecosystem that was not checked or a count that does not add up is an error.
- Text from the service or a lockfile goes through `text.rs`, and all output through `output.rs`. What a file of the project can hold, such as a name or a declared version, is shown only in the form of one (`to_token`, `to_range`), never as a sentence.
- Exit codes and the JSON output are a public contract: 0 passed, 1 findings, 2 not checked or not completely, 3 a login is needed. Raise `SCHEMA_VERSION` when a field goes away or changes.
- Pick releases of crates that are at least 7 days old, and keep them few.
- `audit.yml` checks the crates in `Cargo.lock` for known vulnerabilities and malware with `shk deps audit`, for every pull request and every day. On a machine with `shk`: `shk deps audit --update`.
- The test of the real keychain only runs with `PKSCAN_TEST_KEYCHAIN=1`, as in CI, because the keychain of a person is not for tests.
- The tests need no network: `tests/cli.rs` runs the program against a server on the same machine. `live-check.yml` runs it against the real service, which notices when that answers in another way.

## The skill

`npx skills update` and `npx skills add` take what is on `main`, and `pkscan skill install` what was released. So `main` must not describe an option before its release.

## Releases

- `release.yml` is started by hand on `main`, and publishes the version in `Cargo.toml` on GitHub. Never publish from a machine.
- The names of the files of a release are a public contract, because the addresses of the installers end with them.
- The installers check what they download against the checksums that `package.sh` writes into them. Keep them in ASCII, for a POSIX shell and Windows PowerShell 5.1, and without need of an administrator.
- `pkscan` is not on npm. Until the name belongs to us there, nothing may tell people or agents to run `npx pkscan`, which could be a program of somebody else.

## Guardrails

From `CONTRIBUTING.md` / `SECURITY.md` / `SKILL.md`. They shape what you can and cannot add:

- **Never read or transmit** `.npmrc`, `auth.json`, auth tokens, env files, or registry credentials. No recursive collection of files.
- All outbound requests must have explicit, bounded timeouts.
- When you change what is sent to the API, update all consumer-facing files above in the same PR.

## shk

`shk.toml`, the skill in `.agents/skills/shk/` and `.claude/skills/shk/`, and the hooks in `.claude/settings.json`, `.codex/config.toml` and `.cursor/hooks.json` belong to [shk](https://github.com/Kazuki-tam/security-harness-kit). It keeps an agent from reading secrets and scans what it reads and sends.

- Do not edit the skill and the hooks by hand. After an update of `shk`: `shk skills install --force` and `shk hooks install-ai`, each with `--tool claude-code`, `--tool codex` and `--tool cursor`.
- The hooks call `shk`. Without it, Claude Code refuses the tools that they guard.
- `[action_guard].allow` in `shk.toml` names `src/credentials.rs`, which the guard would take for a file of secrets. Add no pattern there that also fits a real one.
- The version of `shk` in `audit.yml` is pinned with the checksum of its archive. Change both together.

## Pull requests

- Keep each PR focused on one user-visible change or one maintenance concern.
- Run the checks above, and for the skill also `npx skills add . --skill package-scanner-cli --list`.
- In the PR description include: what changed, why, how it was tested, and whether the data-handling model changed.

## Style

- Rust: `rustfmt`, edition 2024, no `unsafe`.
