# PackageScanner CLI Reference

## Path contexts

- **Developing this repository:** examples use `node skills/package-scanner-cli/scripts/package_scanner.js` from the repo root.
- **Installed skill:** from the skill folder (where `SKILL.md` lives), use `node scripts/package_scanner.js`. If `pnpm build` emitted additional modules under `scripts/`, ship them alongside the entry file.
- **Portable use:** prefer `curl` or inline Node.js below when the helper path is unknown.

## Hosted API Base URL

```text
https://www.package-scanner.dev/api
```

## Portability Rule

Public skill installs are copied into agent-specific directories, so do not assume the helper script is available at a repo-relative path in the current workspace.

- If `skills/package-scanner-cli/scripts/package_scanner.js` exists in the current workspace, you may use it.
- Otherwise, use the portable HTTP examples below.

## Helper CLI

```bash
node skills/package-scanner-cli/scripts/package_scanner.js --help
```

## Commands

### Analyze a lockfile

```bash
curl -sS --fail-with-body --max-time 120 --data-binary "@pnpm-lock.yaml" \
  "https://www.package-scanner.dev/api/ci/analyze/raw?manager=pnpm"
```

### Analyze `package.json`, alone or with a lockfile

```bash
node skills/package-scanner-cli/scripts/package_scanner.js analyze \
  --lockfile pnpm-lock.yaml \
  --package-json package.json \
  --metadata-check
```

### Search known malware hits

```bash
curl -fsS "https://www.package-scanner.dev/api/malware-db/search?name=event-stream&version=3.3.6"
```

### Inspect metadata signals

```bash
curl -fsS "https://www.package-scanner.dev/api/package/metadata?name=react&version=19.1.1"
```

### Inspect published vulnerabilities

```bash
curl -fsS "https://www.package-scanner.dev/api/package/vulnerabilities?name=lodash&version=4.17.20"
```

### Re-open an existing report

```bash
curl -fsS "https://www.package-scanner.dev/api/report/an_example123"
```

### Measure the install size

```bash
curl -sS --fail-with-body --max-time 120 \
  "https://www.package-scanner.dev/api/report/an_example123/install-size?limit=10"
```

### Analyze `package.json` without the helper script

```bash
node - <<'JS'
const fs = require("node:fs");
const https = require("node:https");

const payload = JSON.stringify({
  lockfileContent: fs.readFileSync("pnpm-lock.yaml", "utf8"),
  manager: "pnpm",
  packageJsonContent: fs.readFileSync("package.json", "utf8"),
  options: { enableMetadataCheck: true },
});

const req = https.request(
  "https://www.package-scanner.dev/api/ci/analyze",
  {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "Content-Length": Buffer.byteLength(payload),
      Accept: "application/json",
    },
  },
  (res) => {
    const chunks = [];
    res.on("data", (chunk) => chunks.push(chunk));
    res.on("end", () => {
      process.stdout.write(Buffer.concat(chunks).toString("utf8"));
    });
  }
);

req.setTimeout(120000, () => req.destroy(new Error("Request timed out")));
req.on("error", (error) => {
  process.stderr.write(`${error.message}\n`);
  process.exit(1);
});
req.write(payload);
req.end();
JS
```

## Raw HTTP Endpoints

- `GET /health`
- `GET /malware-db/search?name=<pkg>&version=<ver>`
- `GET /package/metadata?name=<pkg>&version=<ver>`
- `GET /package/vulnerabilities?name=<pkg>&version=<ver>`
- `GET /report/<analysisId>`
- `GET /report/<analysisId>/install-size?limit=<1-100>`
- `POST /ci/analyze/raw?manager=<npm|pnpm|yarn|bun>`
- `POST /ci/analyze`

## `POST /ci/analyze/raw`

The request body is the lockfile itself, unchanged. Use `--data-binary`, because `--data` removes line breaks. `manager` is required.

```json
{
  "analysisId": "an_example123",
  "status": "completed",
  "summary": { "total": 357, "malwareCount": 0, "vulnerabilityCount": 1 },
  "packages": [
    { "name": "lodash", "version": "4.17.20", "type": "indirect", "dependencyPath": [] }
  ],
  "malware": [],
  "vulnerabilities": [
    { "packageName": "lodash", "version": "4.17.20", "vulnId": "GHSA-35jh-r3h4-6jhm" }
  ],
  "omittedPackageCount": 356
}
```

- `packages` lists only the packages with a malware or vulnerability finding. `omittedPackageCount` is the number left out.
- `GET /report/<analysisId>` returns the full package list for about 30 minutes.
- It does not accept `package.json` or run the metadata check. Use `POST /ci/analyze` for those.
- `yarn.lock` does not record which packages are direct dependencies. Use `POST /ci/analyze` with `package.json` when that matters.

Errors, none of which is a clean result:

- `400`: the body is empty, `manager` is missing or unknown, or the lockfile could not be read.
- `413`: the file is larger than 4.5 MB.
- `422`: no package was found, so nothing was checked. Check `manager`, and that the file was sent unchanged.

## `POST /ci/analyze` body

```json
{
  "lockfileContent": "...optional...",
  "manager": "npm",
  "packageJsonContent": "...optional...",
  "options": {
    "enableMetadataCheck": true,
    "enableInstallSize": true
  }
}
```

Rules:

- At least one of `lockfileContent` or `packageJsonContent` is required.
- `manager` is required when `lockfileContent` is present.
- `enableMetadataCheck` requires `packageJsonContent`.
- `enableInstallSize` adds `installSize` to the response, with the 10 heaviest direct dependencies. This endpoint stores no report, so its `analysisId` does not work with `GET /report/<analysisId>`.
- Helper CLI validation accepts only `package.json` for `--package-json`.
- Helper CLI validation accepts only `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, or `bun.lock` for `--lockfile`.
- Helper CLI validation rejects sensitive filenames such as `.npmrc`, `.env*`, and `credentials.json`.
- `bun.lockb` is not supported.

## Install size

`GET /report/<analysisId>/install-size` takes the `analysisId` of a lockfile scan (`POST /ci/analyze/raw`), for about 30 minutes after it. `limit` is the number of dependencies to list, 10 by default. `POST /ci/analyze` returns the same data as `installSize`, without `analysisId`.

```json
{
  "analysisId": "an_example123",
  "totalBytes": 436000000,
  "packageCount": 357,
  "includesTransitive": true,
  "directDependenciesGuessed": false,
  "dependencies": [
    {
      "name": "next",
      "version": "16.0.0",
      "isDev": false,
      "neededByOthers": false,
      "freedBytes": 210000000,
      "bytes": 210000000,
      "packageCount": 12,
      "heaviestPackages": [{ "name": "next", "version": "16.0.0", "bytes": 190000000 }],
      "platformSpecific": { "packageCount": 24, "bytes": 800000000 },
      "unmeasuredCount": 0
    }
  ],
  "omittedDependencyCount": 41,
  "sharedBySeveral": {
    "bytes": 60000000,
    "packageCount": 120,
    "heaviestPackages": [],
    "platformSpecific": { "packageCount": 0, "bytes": 0 },
    "unmeasuredCount": 0
  },
  "unknownOrigin": null,
  "platformSpecific": { "packageCount": 60, "bytes": 1200000000 },
  "unrecordedCount": 2,
  "unansweredCount": 0
}
```

- All sizes are unpacked bytes as the npm registry records them. They say nothing about a browser bundle.
- `dependencies` are the direct dependencies, heaviest first, each with the packages that only it brings in. `freedBytes` is what removing it frees, `0` when `neededByOthers` is `true`.
- `sharedBySeveral` holds what two or more direct dependencies bring in. Removing one of them frees none of it.
- `unknownOrigin` holds what the lockfile does not trace back to a direct dependency.
- `includesTransitive` is `false` when only a `package.json` was analyzed. The total then covers the direct dependencies alone.
- `directDependenciesGuessed` is `true` when the lockfile does not name its direct dependencies (`yarn.lock`, and `package-lock.json` from npm 6 or older) and no `package.json` came with it. A direct dependency that others need as well is then missing from the list, so `freedBytes` is an estimate. Use `POST /ci/analyze` with both files instead.
- `platformSpecific` counts every OS and CPU build in the lockfile. Only the ones for the system at hand get installed, so they are in no total.
- `unrecordedCount`: the registry has no size for these, for example private packages, git dependencies and very old releases. A direct dependency of which no size is known is not in `dependencies`.
- `unansweredCount`: the registry did not answer in time. The total is too low. The same request again fills the gap.

`GET /package/metadata` returns `unpackedSize` (bytes) and `fileCount` of the package itself, without its dependencies. Either is `null` when the registry has no record.

## Incomplete vulnerability checks

Vulnerability data comes from OSV. When OSV does not respond, the API still returns `200` with the results it has, so read these fields before treating zero hits as clean.

`POST /ci/analyze` and `GET /report/<analysisId>`:

```json
{
  "summary": {
    "total": 12,
    "malwareCount": 0,
    "vulnerabilityCount": 0,
    "vulnerabilityUncheckedCount": 3
  },
  "packages": [
    {
      "name": "example-package",
      "version": "1.2.3",
      "type": "direct",
      "vulnerabilityUnchecked": true
    }
  ]
}
```

- `summary.vulnerabilityUncheckedCount`: number of packages OSV gave no answer for. Omitted when every package was checked.
- `packages[].vulnerabilityUnchecked`: `true` on each affected package, otherwise omitted.
- `POST /ci/analyze/raw` returns the same count, but not the affected packages. Get them from `GET /report/<analysisId>`.
- A stored report keeps the result of its original scan. Scan the lockfile again to repeat the check.

`GET /package/vulnerabilities` returns a `status`:

- `ok`: the check completed, so zero `hits` means none were found.
- `lookup-failed`: OSV did not respond. Try again later.
- `version-unresolved`: the version could not be resolved, so nothing was checked. Pass an exact `version`.

## Fallback curl example

```bash
curl -fsS "https://www.package-scanner.dev/api/malware-db/search?name=event-stream&version=3.3.6"
```

## Repo-local helper examples

```bash
node skills/package-scanner-cli/scripts/package_scanner.js search --name event-stream --version 3.3.6
node skills/package-scanner-cli/scripts/package_scanner.js metadata --name react --version 19.1.1
node skills/package-scanner-cli/scripts/package_scanner.js vulnerabilities --name lodash --version 4.17.20
```
