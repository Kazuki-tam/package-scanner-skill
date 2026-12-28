import { execFileSync } from "node:child_process";
import { mkdtemp, rm, symlink, truncate, writeFile } from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { getTimeout, main, readText, requestJson } from "../src/package_scanner";
import { MAX_FILE_BYTES } from "../src/read_text";
import { withHttpServer } from "./helpers";

let directory: string;

beforeEach(async () => {
  directory = await mkdtemp(path.join(os.tmpdir(), "package-scanner-hardening-"));
});

afterEach(async () => {
  vi.restoreAllMocks();
  await rm(directory, { recursive: true, force: true });
});

describe("readText", () => {
  it("refuses a file larger than the service takes, before reading it", async () => {
    const filePath = path.join(directory, "package-lock.json");
    await writeFile(filePath, "{}");
    await truncate(filePath, MAX_FILE_BYTES + 1);

    expect(() => readText(filePath)).toThrow(/File is larger than the limit of 12 MB/);
  });

  it("refuses what is no regular file, and does not wait for a pipe", async () => {
    expect(() => readText(directory)).toThrow(/Not a regular file|EISDIR/);

    if (process.platform !== "win32") {
      const pipe = path.join(directory, "yarn.lock");
      execFileSync("mkfifo", [pipe]);
      expect(() => readText(pipe)).toThrow("Not a regular file");
    }
  });

  it("reads the file behind a link", async () => {
    const filePath = path.join(directory, "bun.lock");
    await writeFile(filePath, "lock");
    await symlink(filePath, path.join(directory, "link"));

    expect(readText(path.join(directory, "link"))).toBe("lock");
  });
});

describe("getTimeout", () => {
  it("refuses a value that the timer would turn into no time at all", () => {
    expect(getTimeout("3600")).toBe(3600);
    expect(() => getTimeout("2147484")).toThrow("--timeout must be at most 3600 seconds");
  });
});

describe("requestJson", () => {
  it("shortens the text of a failed answer, and takes its control characters out", async () => {
    await withHttpServer(
      (_req, res) => {
        res.statusCode = 500;
        res.end(`\u001b[2Jdown\u0007\n${"x".repeat(5000)}`);
      },
      async (baseUrl) => {
        const error = await requestJson("GET", `${baseUrl}/health`).catch(
          (caught: Error) => caught,
        );

        expect((error as Error).message).toMatch(/^HTTP 500: \[2Jdown\nx+…$/);
        expect((error as Error).message.length).toBeLessThan(2100);
      },
    );
  });

  it("ends an answer that is larger than any report", async () => {
    const piece = Buffer.alloc(1024 * 1024, "a");

    await withHttpServer(
      (_req, res) => {
        const send = (): void => {
          while (!res.destroyed && res.write(piece));
          if (!res.destroyed) res.once("drain", send);
        };
        res.on("error", () => {});
        send();
      },
      async (baseUrl) => {
        await expect(requestJson("GET", `${baseUrl}/large`)).rejects.toThrow(
          "Request failed: Response is larger than the limit of 64 MB",
        );
      },
    );
  }, 30_000);

  it("leaves no timer behind when the address cannot be used", async () => {
    vi.useFakeTimers();

    try {
      await expect(requestJson("GET", "not a url")).rejects.toThrow();
      expect(vi.getTimerCount()).toBe(0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("main", () => {
  it("runs the command of the arguments", async () => {
    const write = vi.spyOn(process.stdout, "write").mockImplementation(() => true);

    await main(["--help"]);

    expect(write.mock.calls.join("")).toContain("PackageScanner CLI helper");
  });
});
