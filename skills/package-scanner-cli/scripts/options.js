"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.getTimeout = getTimeout;
exports.getBaseUrl = getBaseUrl;
exports.requireOption = requireOption;
const constants_1 = require("./constants");
const cli_error_1 = require("./cli_error");
function getTimeout(value) {
    if (value === undefined) {
        return 120;
    }
    if (typeof value !== "string") {
        (0, cli_error_1.fail)("--timeout must be a positive number");
    }
    const parsed = Number(value);
    if (!Number.isFinite(parsed) || parsed <= 0) {
        (0, cli_error_1.fail)("--timeout must be a positive number");
    }
    return parsed;
}
const LOOPBACK_HOSTNAMES = new Set(["localhost", "127.0.0.1", "[::1]"]);
/**
 * The files of a project are sent to this address, so it must be encrypted. Plain HTTP is left
 * for a server on the same machine.
 */
function getBaseUrl(value) {
    if (typeof value !== "string" || !value) {
        return constants_1.DEFAULT_BASE_URL;
    }
    let url;
    try {
        url = new URL(value);
    }
    catch {
        (0, cli_error_1.fail)("--base-url must be a valid URL");
    }
    const isLoopbackHttp = url.protocol === "http:" && LOOPBACK_HOSTNAMES.has(url.hostname);
    if (url.protocol !== "https:" && !isLoopbackHttp) {
        (0, cli_error_1.fail)("--base-url must use HTTPS. Plain HTTP is only accepted for localhost.");
    }
    if (url.username || url.password) {
        (0, cli_error_1.fail)("--base-url must not include credentials");
    }
    return value;
}
function requireOption(options, name) {
    const value = options[name];
    if (typeof value !== "string" || value.length === 0) {
        const cliName = name.replace(/[A-Z]/g, (char) => `-${char.toLowerCase()}`);
        (0, cli_error_1.fail)(`Missing required option: --${cliName}`);
    }
    return value;
}
