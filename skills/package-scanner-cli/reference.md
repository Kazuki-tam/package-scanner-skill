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
    "enableMetadataCheck": true
  }
}
```

Rules:

- At least one of `lockfileContent` or `packageJsonContent` is required.
- `manager` is required when `lockfileContent` is present.
- `enableMetadataCheck` requires `packageJsonContent`.
- Helper CLI validation accepts only `package.json` for `--package-json`.
- Helper CLI validation accepts only `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, or `bun.lock` for `--lockfile`.
- Helper CLI validation rejects sensitive filenames such as `.npmrc`, `.env*`, and `credentials.json`.
- `bun.lockb` is not supported.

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
