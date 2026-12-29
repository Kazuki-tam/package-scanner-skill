"use strict";
Object.defineProperty(exports, "__esModule", { value: true });
exports.executeCommand = executeCommand;
const analyze_payload_1 = require("./analyze_payload");
const cli_error_1 = require("./cli_error");
const constants_1 = require("./constants");
const options_1 = require("./options");
const argv_1 = require("./argv");
const print_1 = require("./print");
const read_text_1 = require("./read_text");
const request_json_1 = require("./request_json");
const url_1 = require("./url");
function createCommandContext(overrides = {}) {
    return {
        readText: read_text_1.readText,
        requestJson: request_json_1.requestJson,
        writeStdout: (text) => {
            process.stdout.write(text);
        },
        ...overrides,
    };
}
async function fetchAndPrintJson(method, url, context, options = {}) {
    (0, print_1.printJson)(await context.requestJson(method, url, options), context.writeStdout);
}
function getOptionalString(value) {
    return typeof value === "string" ? value : undefined;
}
/** npm and PyPI have different packages with the same names, so a wrong value must not be ignored. */
function getEcosystem(options, known) {
    const ecosystem = getOptionalString(options.ecosystem);
    if (ecosystem !== undefined && !known.includes(ecosystem)) {
        const hint = constants_1.WORDPRESS_ECOSYSTEMS.includes(ecosystem)
            ? " For WordPress, only the command vulnerabilities is available."
            : "";
        (0, cli_error_1.fail)(`--ecosystem must be one of ${known.join(", ")}.${hint}`);
    }
    return ecosystem;
}
async function fetchNamedPackageJson(pathname, { baseUrl, context, options, timeout }, ecosystems) {
    const url = (0, url_1.buildUrl)(baseUrl, pathname, {
        name: (0, options_1.requireOption)(options, "name"),
        version: getOptionalString(options.version),
        ecosystem: getEcosystem(options, ecosystems),
    });
    await fetchAndPrintJson("GET", url, context, { timeout });
}
function createGetHandler(pathname) {
    return async ({ baseUrl, context, timeout }) => {
        const url = (0, url_1.buildUrl)(baseUrl, pathname);
        await fetchAndPrintJson("GET", url, context, { timeout });
    };
}
function createNamedPackageHandler(pathname, ecosystems = constants_1.ECOSYSTEMS) {
    return async (runtime) => {
        await fetchNamedPackageJson(pathname, runtime, ecosystems);
    };
}
function createReportHandler() {
    return async ({ baseUrl, context, options, timeout }) => {
        const analysisId = encodeURIComponent((0, options_1.requireOption)(options, "analysisId"));
        const url = (0, url_1.buildUrl)(baseUrl, `/report/${analysisId}`);
        await fetchAndPrintJson("GET", url, context, { timeout });
    };
}
function createInstallSizeHandler() {
    return async ({ baseUrl, context, options, timeout }) => {
        const analysisId = encodeURIComponent((0, options_1.requireOption)(options, "analysisId"));
        const url = (0, url_1.buildUrl)(baseUrl, `/report/${analysisId}/install-size`, {
            limit: getOptionalString(options.limit),
        });
        await fetchAndPrintJson("GET", url, context, { timeout });
    };
}
function createAnalyzeHandler() {
    return async ({ baseUrl, context, options, timeout }) => {
        const url = (0, url_1.buildUrl)(baseUrl, "/ci/analyze");
        const payload = (0, analyze_payload_1.createAnalyzePayload)(options, context.readText);
        await fetchAndPrintJson("POST", url, context, { payload, timeout });
    };
}
const COMMAND_HANDLERS = {
    health: createGetHandler("/health"),
    search: createNamedPackageHandler("/malware-db/search"),
    metadata: createNamedPackageHandler("/package/metadata"),
    vulnerabilities: createNamedPackageHandler("/package/vulnerabilities", [
        ...constants_1.ECOSYSTEMS,
        ...constants_1.WORDPRESS_ECOSYSTEMS,
    ]),
    report: createReportHandler(),
    "install-size": createInstallSizeHandler(),
    analyze: createAnalyzeHandler(),
};
async function executeCommand(argv, contextOverrides = {}) {
    const parsed = (0, argv_1.parseArgv)(argv);
    const context = createCommandContext(contextOverrides);
    if ("help" in parsed) {
        (0, print_1.printUsage)(context.writeStdout);
        return;
    }
    const timeout = (0, options_1.getTimeout)(parsed.options.timeout);
    const baseUrl = (0, options_1.getBaseUrl)(parsed.options.baseUrl);
    // Only its own entries: "constructor" would otherwise find a function of every object.
    if (!Object.hasOwn(COMMAND_HANDLERS, parsed.command)) {
        (0, cli_error_1.fail)(`Unknown command: ${parsed.command}`);
    }
    const handler = COMMAND_HANDLERS[parsed.command];
    await handler({
        baseUrl,
        context,
        options: parsed.options,
        timeout,
    });
}
