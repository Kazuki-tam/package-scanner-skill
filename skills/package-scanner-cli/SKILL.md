---
name: package-scanner-cli
description: Scan npm dependencies through the public PackageScanner HTTP API. Send a lockfile directly with curl, and use the Node.js helper script or raw HTTP calls for package.json and registry metadata. Use when the user asks to inspect package.json, package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, suspicious npm packages, supply-chain risk, malware hits, registry metadata, or dependency vulnerabilities, or asks which npm dependencies make node_modules or the install size heavy.
---

# PackageScanner CLI

## Purpose

Use this skill for dependency security checks, and to find what makes an install heavy, when the agent should work through shell commands and the public PackageScanner HTTP API, not MCP.

## Quick Start

1. To scan a lockfile, send the file with `curl` (see [Lockfile scan](#lockfile-scan)). The response lists only the packages with findings, so it stays short.
2. Use `search`, `metadata`, or `vulnerabilities` for a single package investigation.
3. Prefer lockfile analysis over `package.json` analysis when a supported lockfile exists.
4. Use `analyze` only when `package.json` is part of the scan, for example for `--metadata-check`. If the helper exists in the workspace, prefer `node scripts/package_scanner.js` from the skill directory, or the repo path below when developing this repository.
5. If the helper is not present, use the raw HTTP patterns in [reference.md](reference.md). Do not assume a repo-relative helper path after installation.

## Commands

### Lockfile scan

```bash
curl -sS --fail-with-body --max-time 120 --data-binary "@pnpm-lock.yaml" \
  "https://www.package-scanner.dev/api/ci/analyze/raw?manager=pnpm"
```

Set `manager` to match the file: `npm` for `package-lock.json`, `pnpm` for `pnpm-lock.yaml`, `yarn` for `yarn.lock`, `bun` for `bun.lock`. The limit is 4.5 MB.

### Scan with `package.json` and metadata (this repository clone)

```bash
node skills/package-scanner-cli/scripts/package_scanner.js analyze --lockfile pnpm-lock.yaml --package-json package.json --metadata-check
```

### Single package checks (this repository clone)

```bash
node skills/package-scanner-cli/scripts/package_scanner.js search --name event-stream --version 3.3.6
node skills/package-scanner-cli/scripts/package_scanner.js metadata --name react --version 19.1.1
node skills/package-scanner-cli/scripts/package_scanner.js vulnerabilities --name lodash --version 4.17.20
```

### Install size

Scan the lockfile first, then pass its `analysisId`:

```bash
curl -sS --fail-with-body --max-time 120 \
  "https://www.package-scanner.dev/api/report/an_example123/install-size?limit=10"
```

For `yarn.lock`, and for `package-lock.json` from npm 6 or older, the direct dependencies are guessed unless `package.json` comes with the file. Use `analyze` with both files. Its response lists every package, so keep only the parts you need:

```bash
node skills/package-scanner-cli/scripts/package_scanner.js analyze --lockfile yarn.lock --package-json package.json --install-size \
  | node -p 'const { summary, malware, installSize } = JSON.parse(fs.readFileSync(0)); JSON.stringify({ summary, malware, installSize }, null, 2)'
```

### Installed skill copy

From the directory that contains `SKILL.md` and `scripts/`:

```bash
node scripts/package_scanner.js --help
```

## Workflow

### 1. Choose the smallest command

- `curl` to `/ci/analyze/raw`: scan a lockfile
- `analyze`: scan `package.json`, alone or with a lockfile
- `search`: check known malware hits for a package name or version
- `metadata`: inspect release freshness, license, risk alerts, and the unpacked size of the package itself
- `vulnerabilities`: inspect published vulnerability hits
- `report`: re-open an existing `analysisId`
- `install-size`: list the heaviest direct dependencies of an `analysisId` from a lockfile scan
- `health`: verify the hosted API is reachable

### 2. Input rules

- Supported lockfiles: `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`
- `--package-json` only accepts files named `package.json`
- Reject sensitive filenames such as `.npmrc`, `.env*`, and `credentials.json`
- Do not use `bun.lockb`
- `curl` does not check the filename as the helper does. Send only one of the supported lockfiles, unchanged
- Pass `--metadata-check` only when `package.json` is available
- For a full dependency scan, only send files after confirming it is acceptable to upload the manifest or lockfile to the public PackageScanner service

### 3. Reporting rules

Always summarize:

- What was scanned
- Whether malware hits were found
- Whether vulnerability hits were found
- How many packages could not be checked for vulnerabilities, if any
- Whether metadata alerts were found
- The most important risky package names and versions
- The `analysisId` when the scan returned one

Zero vulnerability hits only means "none found" when every package was checked. Before you report a clean result, look for an incomplete check:

- Lockfile scan / `analyze` / `report`: `summary.vulnerabilityUncheckedCount` is above `0`. In `analyze` and `report`, the affected entries in `packages` have `vulnerabilityUnchecked: true`. A lockfile scan leaves them out, so use `report` to get their names.
- `vulnerabilities`: `status` is `lookup-failed` or `version-unresolved` instead of `ok`.

In that case, do not call the packages safe or clean. Say how many could not be checked, still report the malware result and any hits that were returned, and suggest running the check again later (for `version-unresolved`, with an exact version). Re-opening the same `analysisId` does not repeat the check.

After a lockfile scan, take the number of scanned packages from `summary.total`, not from the length of `packages`. An error response, such as `422` when no package was found, means that nothing was checked. It is not a clean result.

For an install size question, answer that question and leave the security summary out unless there are findings:

- Give `totalBytes`, then the heaviest `dependencies` with their `freedBytes`, which is what removing that one dependency frees.
- `neededByOthers: true` means that removing the dependency alone frees nothing. Do not suggest it as a saving.
- Say that these are unpacked sizes on disk, not the size of a browser bundle. A heavy package can add nothing to a bundle.
- When `directDependenciesGuessed` is `true`, call the savings an estimate.
- OS and CPU specific packages are not in the totals. Mention `platformSpecific` when it is large.
- When `unansweredCount` is above `0`, the total is too low. Say so, and ask again to fill the gap.
- A size is not a risk. Before you suggest removing a dependency, check in the code whether it is used.

### 4. Execution rules

- **This repository clone:** `node skills/package-scanner-cli/scripts/package_scanner.js …`
- **Installed skill directory:** `node scripts/package_scanner.js …` (keep sibling `.js` files in `scripts/` if the build emitted more than one file)
- **No helper in workspace:** use the raw HTTP examples in [reference.md](reference.md)
- For single-package lookups, prefer `curl` because it avoids creating temporary files
- For lockfile scans, use `curl` even when the helper exists
- For scans that include `package.json` without the helper script, use a short inline Node.js snippet that reads the local `package.json` and any lockfile and posts JSON to `POST /ci/analyze`

## Guardrails

- The hosted API is public. If the repository looks sensitive, confirm before sending private manifests or lockfiles.
- The install size check makes the service send all package names and versions, private ones included, to the public npm registry. Run it only when the user asks about size.
- Never send `.npmrc`, auth tokens, environment files, or registry credentials.
- Treat the output as a strong signal, not irreversible proof of compromise.
- Do not claim a package is compromised unless the response actually contains malware or vulnerability findings.
- Do not claim a package or project is clean when the vulnerability check was incomplete (see Reporting rules).
- If the helper script is unavailable, fall back to the raw HTTP examples in [reference.md](reference.md).
- For installation and extraction guidance, see [README.md](README.md). For example prompts, see [examples.md](examples.md).
