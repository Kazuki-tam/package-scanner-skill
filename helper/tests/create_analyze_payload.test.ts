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

  it.each([
    ["uv.lock", "uv"],
    ["poetry.lock", "poetry"],
    ["requirements.txt", "pip"],
  ])("sends a %s alone as %s, or with the files of npm", (name, manager) => {
    const read = (filePath: string) => `${filePath}-content`;

    expect(createAnalyzePayload({ lockfile: name }, read)).toEqual({
      lockfileContent: `${name}-content`,
      manager,
    });
    expect(createAnalyzePayload({ pythonLock: name }, read)).toEqual({
      pythonLockContent: `${name}-content`,
    });
    expect(createAnalyzePayload({ lockfile: "bun.lock", pythonLock: `api/${name}` }, read)).toEqual(
      {
        lockfileContent: "bun.lock-content",
        manager: "bun",
        pythonLockContent: `api/${name}-content`,
      },
    );
  });

  it("sends the lists of WordPress alone, or with a lockfile", () => {
    const read = (filePath: string) => `${filePath}-content`;
    const lists = { wordpressPlugins: "x/wp-plugins.json", wordpressThemes: "wp-themes.json" };
    const contents = {
      wordpressPluginsContent: "x/wp-plugins.json-content",
      wordpressThemesContent: "wp-themes.json-content",
    };

    expect(createAnalyzePayload(lists, read)).toEqual(contents);
    expect(createAnalyzePayload({ composerLock: "composer.lock", ...lists }, read)).toEqual({
      composerLockContent: "composer.lock-content",
      ...contents,
    });
  });

  it("takes the credentials out of the addresses in a file of Python", () => {
    const read = () =>
      [
        "--index-url https://user:secret@pypi.example/simple?token=secret",
        'app @ git+https://secret@git.example/app@v1#egg=app ; python_version > "3"',
        "--extra-index-url https://user:it's?a#secret@pypi.example/simple",
        "requests==2.32.3",
      ].join("\n");
    const expected = [
      "--index-url https://pypi.example/simple",
      'app @ git+https://git.example/app@v1#egg=app ; python_version > "3"',
      "--extra-index-url https://pypi.example/simple",
      "requests==2.32.3",
    ].join("\n");

    expect(createAnalyzePayload({ lockfile: "requirements.txt" }, read).lockfileContent).toBe(
      expected,
    );
    expect(createAnalyzePayload({ pythonLock: "requirements.txt" }, read).pythonLockContent).toBe(
      expected,
    );
  });

  it("takes them out of every file of npm and Composer", () => {
    const read = () => '{"a":"git+https://user:secret@git.example/a.git?token=secret#v1"}';
    const payload = createAnalyzePayload(
      { lockfile: "package-lock.json", packageJson: "package.json", composerLock: "composer.lock" },
      read,
    );

    const expected = '{"a":"git+https://git.example/a.git#v1"}';
    expect(payload).toMatchObject({
      lockfileContent: expected,
      packageJsonContent: expected,
      composerLockContent: expected,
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
    [
      {},
      "Provide --lockfile, --composer-lock, --python-lock, --wordpress-plugins, --wordpress-themes and/or --package-json.",
    ],
    [
      {
        lockfile: "/tmp/unknown.lock",
      },
      "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock, or requirements.txt.",
    ],
    [
      {
        lockfile: "/tmp/custom.lock",
        manager: "bun",
      },
      "--lockfile only accepts package-lock.json, pnpm-lock.yaml, yarn.lock, bun.lock, composer.lock, uv.lock, poetry.lock, or requirements.txt.",
    ],
    [
      {
        lockfile: "/tmp/package-lock.json",
        manager: "composer",
      },
      "--manager does not match the lockfile.",
    ],
    [{ lockfile: "/tmp/composer.lock", manager: "npm" }, "--manager does not match the lockfile."],
    [
      { lockfile: "/tmp/package-lock.json", manager: "cargo" },
      "--manager must be one of npm, pnpm, yarn, bun, composer, uv, poetry, pip.",
    ],
    [
      { lockfile: "/tmp/composer.lock", composerLock: "/tmp/composer.lock" },
      "Pass the composer.lock only once.",
    ],
    [{ lockfile: "/tmp/uv.lock", manager: "npm" }, "--manager does not match the lockfile."],
    [{ lockfile: "/tmp/yarn.lock", manager: "pip" }, "--manager does not match the lockfile."],
    [
      { lockfile: "/tmp/uv.lock", pythonLock: "/tmp/requirements.txt" },
      "Pass only one file of Python.",
    ],
    [
      { wordpressPlugins: "/tmp/wp-themes.json" },
      "--wordpress-plugins only accepts files named wp-plugins.json.",
    ],
    [
      { wordpressThemes: "/tmp/themes.json" },
      "--wordpress-themes only accepts files named wp-themes.json.",
    ],
    [{ wordpressThemes: "/tmp/wp-config.php" }, "Refusing to send sensitive file"],
    [
      { pythonLock: "/tmp/pyproject.toml" },
      "--python-lock only accepts files named uv.lock, poetry.lock, or requirements.txt.",
    ],
    [
      { lockfile: "/tmp/uv.lock", installSize: true },
      "--install-size needs an npm lockfile or package.json. Packagist, PyPI and WordPress are not measured.",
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
      "--install-size needs an npm lockfile or package.json. Packagist, PyPI and WordPress are not measured.",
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
