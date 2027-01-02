# PackageScanner reference

`pkscan scan --json` prints the answer of the service under `report`. These are its fields.

## Result of a scan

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

- `ecosystems` lists what was read: `npm`, `composer`, `pypi`, `wordpress-plugins`, `wordpress-themes`, or several of them. Packages and findings have one of these as `ecosystem`. For npm, it is left out.
- `source` of a vulnerability is there when it comes from Wordfence, as for the plugins and themes of WordPress. It has the `url` of the record, and the `notices` that its license asks to show with the description.
- `isPartialRequirements` is `true` when a `requirements.txt` may leave out packages that get installed. The verdict is then never `clear`. The output of `uv export`, `uv pip compile` or pip-compile counts as complete.
- `packages` lists only the packages with a malware or vulnerability finding. `omittedPackageCount` is the number left out.
- `runtime` is present only when a file declares a version of Node.js, PHP, Python or WordPress. See [Language version check](#language-version-check).
- `packageManagers` lists the versions of npm, pnpm, Yarn and Bun that `package-json` or `dockerfile` declares. It is empty when `package-json` was sent but none is declared, and left out when `package-json` was not sent and `dockerfile` has none. Either way, the package manager was not checked. See [Package manager check](#package-manager-check).
- `yarn.lock`, and `package-lock.json` from npm 6 or older, do not record which packages are direct dependencies. Without a `package.json`, they are guessed.

## Assessment

One verdict and the next steps:

```json
{
  "assessment": {
    "verdict": "vulnerable",
    "isComplete": true,
    "highestSeverity": "HIGH",
    "handling": [
      { "finding": "vulnerability", "do": ["..."], "never": ["..."], "tellPerson": ["..."] }
    ],
    "actions": [
      {
        "type": "update-package",
        "name": "ws",
        "version": "7.5.9",
        "isDirect": true,
        "via": null,
        "severity": "HIGH",
        "advisoryIds": ["GHSA-3h5v-q93c-6h6q"],
        "targetVersion": "7.5.10",
        "isBreaking": false,
        "unfixedAdvisoryIds": []
      }
    ]
  }
}
```

- `verdict`: the first that applies of `malicious`, `vulnerable`, `incomplete` (not everything was checked, which is not a pass), `review` (a signal needs a look) and `clear`.
- `handling`: how to act on each kind of finding. The texts are fixed and hold nothing from a package or an advisory. Left out when no package has a finding.
- `actions` for malware:
  - `replace-version`: only some releases of the package are malware. Use exactly `targetVersion`. It can be older than the malicious release, so do not leave a range that accepts both.
  - `remove-package`: no release is known to be safe. With `isReplacementUnchecked: true`, a source did not answer: do not install the release, and scan again before you remove the package for good.
- `actions` for vulnerabilities:
  - `update-package`: `targetVersion` covers every known fix. With `isTargetUnchecked: true`, nobody could tell whether it is malware, so check it first.
  - `no-fix-available`: leave it open and say so. With `isFixUnchecked: true`, there is a fix that could not be checked for malware: scan again later.
  - `maliciousFixes` on either: releases that an advisory names as the fix, but that are known malware. Never install one.
- `plan` tells how to get there when other packages need the old release: `refresh-lockfile`, `update-dependents` (with `steps`) or `override` (with `blockedBy`). Installing the target next to them leaves the old copy in place. There is no `plan` for WordPress, whose plugins and themes are updated one by one, and none for PyPI: when another package holds the old release back, update that one as well.
- `update-wordpress`: WordPress itself lacks security fixes. `targetVersion` has them.
- `analyze-lockfile` with `ecosystem: "pypi"`: the `requirements.txt` may leave packages out. Send a lockfile, or the output of `uv export` or pip-compile.
- A package that is both malware and vulnerable is only listed as malware.

## Accepted vulnerabilities

A JSON array of up to 200 vulnerabilities that a person accepted. Pass the file with `--accepted-vulnerabilities` to every scan, because nothing is remembered between them.

```json
[
  {
    "id": "GHSA-xxxx-xxxx-xxxx",
    "package": "example",
    "reason": "Only used by the build",
    "expires": "2027-03-31"
  }
]
```

- `id` (required): the ID of the advisory, or an alias such as the CVE.
- `package` (optional): the package name. Without it, the entry holds for every package.
- `reason` (required): up to 300 characters. It is sent to the service and appears in the report, so it must not hold anything confidential.
- `expires` (required): the last day the entry holds, in UTC.

An entry without a required field, or with any other field, is refused. Malware cannot be accepted, and neither can a version of Node.js, PHP, Python, WordPress or the package manager.

In the result:

- An accepted finding stays in `vulnerabilities`, with `accepted: { "reason", "expires" }`, and in `summary.vulnerabilityCount`. `assessment.verdict` leaves it out, and `assessment.acceptedCount` tells how many there are.
- `unusedAcceptances` lists the entries without effect. `status: "expired"`: the finding counts again, so ask the user to decide anew. `status: "unmatched"`: the scan has no such finding, because it was fixed or the entry has a typing error. Suggest removing it.
- An entry without a match is not always listed there: not when a package it could be about was not checked, and not when only a `package.json` was sent.

The [guide](https://www.package-scanner.dev/guide/accepted-vulnerabilities) explains when to accept a vulnerability and how to review changes to the list.

## Language version check

A scan checks the versions that the files declare:

- Node.js: `package-json`, `dockerfile`, and `node-version-file`. An npm lockfile does not declare one.
- PHP: `composer-lock`, `dockerfile`, and `php-version-file`. Its entries have `name: "php"`, which is left out for Node.js.
- Python: `python-lock`, `dockerfile`, and `python-version-file`. Its entries have `name: "python"`.
- WordPress itself: `composer-lock`, `dockerfile`, and `wordpress-version-file`. Its entries have `name: "wordpress"`. The lists of plugins and themes do not tell its version.

A `composer.lock`, a `uv.lock` and a `poetry.lock` only hold the range of PHP or Python that the project accepts, such as `^8.2`, not the version that runs. It is usually `allows-vulnerable`, and never changes the verdict. The version of WordPress in a `composer.lock` is the installed one, and counts.

```json
{
  "summary": { "total": 1, "malwareCount": 0, "vulnerabilityCount": 0, "runtimeIssueCount": 1 },
  "runtime": [
    {
      "source": "package-json",
      "field": "volta.node",
      "value": "26.15.0",
      "resolvedVersion": "26.15.0",
      "status": "update-required",
      "fixedVersion": "26.15.1",
      "advisories": [{ "id": "CVE-2026-143945", "severity": "CRITICAL" }]
    }
  ]
}
```

`status` is one of these, among others:

- `ok`: no known vulnerability in the declared version.
- `update-required`: the version has known vulnerabilities. Update to `fixedVersion`.
- `end-of-life`: the release line gets no more security fixes. Move to `fixedVersion`.
- `allows-vulnerable`: the range, for example `>=22` in `engines.node`, also allows vulnerable versions. `safeRange` does not. A range of Python has none.
- `floating`: the value, for example `lts/*`, does not pin a version, so an older installation can still be vulnerable.
- `unknown`: the version could not be checked, which is not a clean result. `unknownReason` says why. `distribution-build` is a PHP or Python of a Linux distribution, which gets fixes without a new version number.

`summary.runtimeIssueCount` does not count `allows-vulnerable`, `floating`, or `unknown`, so read `runtime` even when it is `0`. `summary.runtimeUncheckedCount` is the number of `unknown` entries, omitted when there are none.

## Package manager check

A scan also checks npm, pnpm, Yarn and Bun themselves for known vulnerabilities. The version comes from `packageManager`, `volta`, `devEngines.packageManager` and `engines` in `package.json`, and from what a Dockerfile uses or installs, for example `FROM oven/bun:1.3.4` or `RUN npm install -g pnpm@10`. A lockfile does not declare one.

```json
{
  "summary": {
    "total": 1,
    "malwareCount": 0,
    "vulnerabilityCount": 0,
    "packageManagerIssueCount": 1
  },
  "packageManagers": [
    {
      "name": "bun",
      "source": "package-json",
      "field": "packageManager",
      "value": "bun@1.3.4",
      "resolvedVersion": "1.3.4",
      "status": "update-required",
      "fixedVersion": "1.3.5",
      "advisories": [{ "id": "CVE-2026-24910", "severity": "MEDIUM" }]
    }
  ]
}
```

`status` is one of these:

- `ok`: no known vulnerability in the declared version.
- `update-required`: the version has known vulnerabilities. Update to `fixedVersion`, the nearest release without one. Do not say "or later": a newer release line can have vulnerable releases too. `isBreaking` marks another major version. Without `fixedVersion`, there is no fix yet.
- `allows-vulnerable`: the range, for example `>=9` in `engines.pnpm`, also allows vulnerable versions. `safeRange` does not.
- `floating`: the value, for example `pnpm@10`, does not pin a version, so an older installation can still be vulnerable.
- `unknown`: the version could not be checked, which is not a clean result. `unknownReason` says why. `not-covered` is Yarn 2 or later, or a range that includes it, for which there is no advisory data. On its own, it does not make the verdict `incomplete` when something else was checked.

A vulnerable package manager makes `assessment.verdict` `vulnerable`, even when no package has a finding. It is not counted in `vulnerabilityCount`, but in `summary.packageManagerIssueCount`, which leaves out `allows-vulnerable`, `floating` and `unknown`. `summary.packageManagerUncheckedCount` is the number of entries that could not be checked, omitted when there are none.

## Incomplete checks

When a source does not respond, the service still answers with the results it has. `pkscan` then ends with 2. In the answer:

- `summary.vulnerabilityUncheckedCount`: number of packages that got no answer, and of packages in a private scope. Omitted when every package was checked.
- `summary.runtimeUncheckedCount` and `summary.packageManagerUncheckedCount`: declared versions that could not be judged. `unknownReason` in the entry says why. Scanning again helps only with `lookup-failed`. For most others, the file has to declare an exact version.
- `isPartialRequirements`: a `requirements.txt` may leave out what its packages bring in.

For a single package, `status` is `ok`, `lookup-failed` (try again later) or `version-unresolved` (pass an exact version). `isNameUnconfirmed: true` means that no vulnerability was ever recorded under the name of a WordPress plugin or theme, so check the spelling.

## Saved scans

`pkscan scan --save --json` adds `save`:

- `isSaved`, and `project`, such as `acme/web`
- `scan`: the saved scan with its `url`, or `null`
- `refusal`: why it was not saved, with `code`, `message` and `retryable`, or `null`. The exit code is then never 0, and `report` still has the result
- `changes`: `appeared` and `resolved` since the scan before, or `null` when there is none to compare with

`pkscan status --json` prints the latest saved scan of the main branch in `scan`, with its `report` and `changes`, and ends like `scan`. `scan` is `null` when nothing is saved yet, and the command ends with 2. `scansBeforeMerge` lists those of changes that were not merged yet.

`pkscan projects --json` lists `teams` and `projects`, with `canSave` for each project. `pkscan whoami --json` prints the `account`, and what the user allows in `canRead` and `canSave`.

## Install size

For npm packages only. The service asks the public npm registry for the size of every package by name, private ones included, so run it only when the user asks about size.

`pkscan` leaves no report behind, so send the lockfile and `package.json` with `curl` first, following the rules in [Without pkscan](#without-pkscan), and pass the `analysisId` of the answer within about 30 minutes. `limit` is the number of dependencies to list, 10 by default:

```bash
curl -sS --fail-with-body --max-time 120 \
  -F "lockfile=@package-lock.json" -F "package-json=@package.json" \
  "https://www.package-scanner.dev/api/ci/analyze/raw?manager=npm"
curl -sS --fail-with-body --max-time 120 \
  "https://www.package-scanner.dev/api/report/an_example123/install-size?limit=10"
```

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
- `directDependenciesGuessed` is `true` when the lockfile does not name its direct dependencies (`yarn.lock`, and `package-lock.json` from npm 6 or older) and no `package.json` was sent with it. A direct dependency that others need as well is then missing from the list, so `freedBytes` is an estimate. Scan again with both files (`-F "lockfile=@yarn.lock" -F "package-json=@package.json"`), and use the new `analysisId`.
- `platformSpecific` counts every OS and CPU build in the lockfile. Only the ones for the system at hand get installed, so they are in no total.
- `unrecordedCount`: the registry has no size for these, for example private packages, git dependencies and very old releases. A direct dependency of which no size is known is not in `dependencies`.
- `unansweredCount`: the registry did not answer in time. The total is too low. The same request again fills the gap.

`GET /package/metadata` returns `unpackedSize` (bytes) and `fileCount` of the package itself, without its dependencies. Either is `null` when the registry has no record.

When you report it, give `totalBytes`, then the heaviest `dependencies` with their `freedBytes`. Do not suggest one with `neededByOthers: true` as a saving, call the savings an estimate when `directDependenciesGuessed` is `true`, and check in the code whether a dependency is used before you suggest removing it. A size is not a risk.

## Without pkscan

Send the files as a multipart form to the service, and look packages up by address. `pkscan` protects the files it sends, and `curl` does not, so first:

- Send only the files in the table below. Never send `.npmrc`, `auth.json`, `wp-config.php`, `.env` files, tokens or keys.
- Check `package.json` and the lockfiles for credentials in addresses, such as `git+https://user:token@github.com/acme/app.git`, or `--index-url https://user:token@…` in a `requirements.txt`. This counts the lines without printing them: `grep -cE '://[^/"[:space:]]+@|[?&](token|sig|signature|key|auth)=' package.json package-lock.json`. The `git@` of an SSH address is no secret. When there are any others, send a copy without them, and tell the user that the file holds them.
- Check that a Dockerfile holds no secrets.
- Name the private scopes of the project (`privateScopes` in `.package-scanner.json`) in the address.

```bash
curl -sS --fail-with-body --max-time 120 \
  -F "lockfile=@package-lock.json" -F "package-json=@package.json" \
  -F "composer-lock=@composer.lock" -F "python-lock=@uv.lock" \
  "https://www.package-scanner.dev/api/ci/analyze/raw?manager=npm&storeReport=false"
curl -sS --fail-with-body --max-time 120 -F "composer-lock=@composer.lock" \
  "https://www.package-scanner.dev/api/ci/analyze/raw?manager=composer&storeReport=false"
```

Leave out the fields of files that the project does not have, and of empty ones. Decide by `assessment.verdict`: only `clear` is a pass.

| Field                      | File                                                                 | Required                                                      |
| -------------------------- | -------------------------------------------------------------------- | ------------------------------------------------------------- |
| `lockfile`                 | `package-lock.json`, `pnpm-lock.yaml`, `yarn.lock`, `bun.lock`       | yes, except with a `manager` of Composer, Python or WordPress |
| `composer-lock`            | `composer.lock`                                                      | with `manager=composer`                                       |
| `python-lock`              | `uv.lock`, `poetry.lock` or `requirements.txt`                       | with `manager=uv`, `poetry` or `pip`                          |
| `wordpress-plugins`        | output of `wp plugin list --format=json`                             | with `manager=wordpress-plugins`                              |
| `wordpress-themes`         | output of `wp theme list --format=json`                              | with `manager=wordpress-themes`                               |
| `package-json`             | `package.json`                                                       | no                                                            |
| `dockerfile`               | Dockerfile                                                           | no                                                            |
| `node-version-file`        | `.nvmrc` or `.node-version`                                          | no                                                            |
| `php-version-file`         | `.php-version`                                                       | no                                                            |
| `python-version-file`      | `.python-version`                                                    | no                                                            |
| `wordpress-version-file`   | `wp-includes/version.php`                                            | no                                                            |
| `accepted-vulnerabilities` | JSON list, see [Accepted vulnerabilities](#accepted-vulnerabilities) | no                                                            |

Each field takes one file. The limit is 4.5 MB for the whole request.

Query parameters, not form fields:

- `manager` is required. With an npm lockfile next to a `composer.lock`, a file of Python or a list of WordPress, it is the one of the npm lockfile.
- `privateScopes` is optional and names your private npm scopes, for example `privateScopes=@acme`. For Composer, `@acme` stands for the packages of the vendor `acme/`, and for PyPI for names that start with `acme-`, which are not checked for malware either. Packages in these scopes are not checked for vulnerabilities, and count in `summary.vulnerabilityUncheckedCount`.
- `storeReport=false` is optional. Without it, the service keeps the report for about 30 minutes, and whoever has its `analysisId` can read it.

Single packages:

```bash
curl -fsS "https://www.package-scanner.dev/api/malware-db/search?name=event-stream&version=3.3.6"
curl -fsS "https://www.package-scanner.dev/api/package/vulnerabilities?name=lodash&version=4.17.20"
curl -fsS "https://www.package-scanner.dev/api/package/metadata?name=react&version=19.1.1"
```

Ask for malware and for vulnerabilities, because each answer covers only one of them. `name` is a package of Composer when it has the form `vendor/name` without an `@`, and one of npm otherwise. Add `ecosystem=pypi` for a package of PyPI. `package/vulnerabilities` also takes `wordpress-plugins` and `wordpress-themes`, with a `version`. `package/metadata` tells when a release came out, its license and its unpacked size.

Errors, none of which is a clean result:

- `400` `NO_FILE`: the lockfile that `manager` names is missing, or a file is empty.
- `400` `UNSUPPORTED_TYPE`: the form has an unknown field name.
- `400` `TOO_MANY_FILES`: the form has two files of the same kind.
- `400` `VALIDATION_ERROR`: for example, the list of accepted vulnerabilities is not valid JSON, or an entry is not valid.
- `400` `DUPLICATE_COMPOSER_LOCK`: the `composer.lock` was sent as `lockfile` and as `composer-lock`. `DUPLICATE_PYTHON_LOCK` is the same for a file of Python, and `DUPLICATE_WORDPRESS_LIST` for a list of WordPress.
- `400` `INVALID_WORDPRESS_LIST`: the file is not the output of WP-CLI with `--format=json`. The message names the command.
- `400` `INVALID_PYTHON_FILE`: the file of Python names no package that can be checked. A `requirements.txt` that only reads other files with `-r` is one: send the file that names the packages.
- `400` with another `code`: `manager` is missing or unknown, or a file could not be read, for example `INVALID_LOCKFILE` or `INVALID_PACKAGE_JSON`.
- `413` `FILE_TOO_LARGE`: the files are larger than 4.5 MB together. The body can be plain text instead of JSON, so go by the HTTP status.
- `422`: no package was found, so nothing was checked. Check `manager`, and that the file was sent unchanged.
