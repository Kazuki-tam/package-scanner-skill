import { mkdtemp, rm, symlink, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import { describe, expect, it } from "vitest";

import { createAnalyzePayload } from "../src/package_scanner";

describe("createAnalyzePayload", () => {
  it.each([
    ["package-lock.json", "npm"],
    ["pnpm-lock.yaml", "pnpm"],
    ["yarn.lock", "yarn"],
    ["bun.lock", "bun"],
  ])("accepts supported lockfiles and infers %s as %s", (lockfileName, manager) => {
    const payload = createAnalyzePayload(
      {
        lockfile: `/tmp/nested/${lockfileName}`,
        packageJson: "/tmp/project/package.json",
        metadataCheck: true,
      },
      (filePath) => `${filePath}-content`,
    );

    expect(payload).toEqual({
      lockfileContent: `/tmp/nested/${lockfileName}-content`,
      manager,
      packageJsonContent: "/tmp/project/package.json-content",
      options: { enableMetadataCheck: true },
    });
  });

  it("sends a composer.lock alone, or with the files of npm", () => {
    const read = (filePath: string) => `${filePath}-content`;

    expect(createAnalyzePayload({ lockfile: "composer.lock" }, read)).toEqual({
      lockfileContent: "composer.lock-content",
      manager: "composer",
    });
    expect(createAnalyzePayload({ composerLock: "composer.lock" }, read)).toEqual({
      composerLockContent: "composer.lock-content",
    });
    expect(
      createAnalyzePayload(
        {
          lockfile: "package-lock.json",
          packageJson: "package.json",
          composerLock: "api/composer.lock",
          installSize: true,
        },
        read,
      ),
    ).toEqual({
      lockfileContent: "package-lock.json-content",
      manager: "npm",
      packageJsonContent: "package.json-content",
      composerLockContent: "api/composer.lock-content",
      options: { enableInstallSize: true },
    });
  });

  it("asks for the install size, with a lockfile alone too", () => {
    const read = () => "content";

    expect(createAnalyzePayload({ lockfile: "bun.lock", installSize: true }, read)).toEqual({
      lockfileContent: "content",
      manager: "bun",
      options: { enableInstallSize: true },
    });
    expect(
      createAnalyzePayload(
        { packageJson: "package.json", installSize: true, metadataCheck: true },
        read,
      ).options,
    ).toEqual({ enableMetadataCheck: true, enableInstallSize: true });
  });

  it("allows package-json only payloads", () => {
    expect(
      createAnalyzePayload(
        {
          packageJson: "/tmp/package.json",
        },
        () => '{"name":"demo"}',
      ),
    ).toEqual({
      packageJsonContent: '{"name":"demo"}',
    });
  });

  it.each([
    [{}, "Provide --lockfile, --composer-lock and/or --package-json."],
    [
      {
        lockfile: "/tmp/unknown.lock",
      },
      "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, or composer.lock.",
    ],
    [
      {
        lockfile: "/tmp/custom.lock",
        manager: "bun",
      },
      "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, or composer.lock.",
    ],
    [
      {
        lockfile: "/tmp/package-lock.json",
        manager: "composer",
      },
      "--manager composer goes with a composer.lock, and with no other lockfile.",
    ],
    [
      { lockfile: "/tmp/composer.lock", manager: "npm" },
      "--manager composer goes with a composer.lock, and with no other lockfile.",
    ],
    [
      { lockfile: "/tmp/package-lock.json", manager: "cargo" },
      "--manager must be one of npm, pnpm, yarn, bun, composer.",
    ],
    [
      { lockfile: "/tmp/composer.lock", composerLock: "/tmp/composer.lock" },
      "Pass the composer.lock only once.",
    ],
    [
      { composerLock: "/tmp/composer.json" },
      "--composer-lock only accepts files named composer.lock.",
    ],
    [
      { composerLock: "/tmp/auth.json" },
      "Refusing to send sensitive file via --composer-lock: auth.json",
    ],
    [
      { composerLock: "/tmp/composer.lock", installSize: true },
      "--install-size needs an npm lockfile or package.json. Packagist does not tell the sizes.",
    ],
    [
      {
        lockfile: "/tmp/package-lock.json",
        metadataCheck: true,
      },
      "--metadata-check requires --package-json.",
    ],
    [
      {
        lockfile: "/tmp/bun.lockb",
      },
      "bun.lockb is not supported. Use bun.lock text format instead.",
    ],
    [
      {
        packageJson: "/tmp/app.json",
      },
      "--package-json only accepts files named package.json.",
    ],
  ])("rejects invalid analyze options: %j", (options, message) => {
    expect(() => createAnalyzePayload(options, () => "unused")).toThrow(message);
  });

  it.each([
    [
      {
        packageJson: "/tmp/.env.production",
      },
      "Refusing to send sensitive file via --package-json: .env.production",
    ],
    [
      {
        lockfile: "/tmp/.npmrc",
      },
      "Refusing to send sensitive file via --lockfile: .npmrc",
    ],
    [
      {
        lockfile: "/tmp/secrets/credentials.json",
      },
      "Refusing to send sensitive file via --lockfile: credentials.json",
    ],
    [
      {
        packageJson: "/tmp/.ssh/id_ed25519",
      },
      "Refusing to send sensitive file via --package-json: id_ed25519",
    ],
  ])("rejects sensitive filenames: %j", (options, message) => {
    expect(() => createAnalyzePayload(options, () => "unused")).toThrow(message);
  });

  it("prioritizes sensitive filename rejection over generic basename errors", () => {
    expect(() =>
      createAnalyzePayload(
        {
          packageJson: "/tmp/.env",
        },
        () => "unused",
      ),
    ).toThrow("Refusing to send sensitive file via --package-json: .env");
  });

  it("rejects a link to a file with another name", () => {
    expect(() =>
      createAnalyzePayload(
        { packageJson: "project/package.json" },
        () => "unused",
        () => "/home/someone/.npmrc",
      ),
    ).toThrow(
      "Refusing to send a file via --package-json that is a link to a file with another name: package.json -> .npmrc",
    );
  });

  it("accepts a link to a file with the same name", () => {
    const payload = createAnalyzePayload(
      { lockfile: "project/yarn.lock" },
      (filePath) => `content of ${filePath}`,
      () => "/workspace/yarn.lock",
    );

    expect(payload).toEqual({ lockfileContent: "content of project/yarn.lock", manager: "yarn" });
  });

  it("follows the links of a real file before it reads it", async () => {
    const directory = await mkdtemp(path.join(os.tmpdir(), "package-scanner-test-"));

    try {
      await writeFile(path.join(directory, "secret.txt"), "not a manifest", "utf8");
      await symlink(path.join(directory, "secret.txt"), path.join(directory, "package.json"));

      expect(() =>
        createAnalyzePayload({ packageJson: path.join(directory, "package.json") }),
      ).toThrow("package.json -> secret.txt");
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });
});
