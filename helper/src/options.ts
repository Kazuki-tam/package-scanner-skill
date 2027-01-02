import { DEFAULT_BASE_URL } from "./constants";
import { fail } from "./cli_error";
import type { CommandOptions } from "./types";

export const MAX_TIMEOUT_SECONDS = 3600;

export function getTimeout(value: string | boolean | undefined): number {
  if (value === undefined) {
    return 120;
  }

  if (typeof value !== "string") {
    fail("--timeout must be a positive number");
  }

  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    fail("--timeout must be a positive number");
  }
  // A timer takes at most 2^31 ms, and fires at once for more.
  if (parsed > MAX_TIMEOUT_SECONDS) {
    fail(`--timeout must be at most ${MAX_TIMEOUT_SECONDS} seconds`);
  }

  return parsed;
}

const LOOPBACK_HOSTNAMES = new Set(["localhost", "127.0.0.1", "[::1]"]);

/**
 * The files of a project are sent to this address, so it must be encrypted. Plain HTTP is left
 * for a server on the same machine.
 */
export function getBaseUrl(value: string | boolean | undefined): string {
  if (typeof value !== "string" || !value) {
    return DEFAULT_BASE_URL;
  }

  let url: URL;
  try {
    url = new URL(value);
  } catch {
    fail("--base-url must be a valid URL");
  }

  const isLoopbackHttp = url.protocol === "http:" && LOOPBACK_HOSTNAMES.has(url.hostname);
  if (url.protocol !== "https:" && !isLoopbackHttp) {
    fail("--base-url must use HTTPS. Plain HTTP is only accepted for localhost.");
  }

  if (url.username || url.password) {
    fail("--base-url must not include credentials");
  }

  return value;
}

export function requireOption(options: CommandOptions, name: string): string {
  const value = options[name];

  if (typeof value !== "string" || value.length === 0) {
    const cliName = name.replace(/[A-Z]/g, (char) => `-${char.toLowerCase()}`);
    fail(`Missing required option: --${cliName}`);
  }

  return value;
}
