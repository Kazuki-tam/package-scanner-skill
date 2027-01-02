#!/usr/bin/env node
// Runs the program for this system. All of them come with the package, so that installing it runs no
// script and downloads nothing else.
"use strict";

const { spawnSync } = require("node:child_process");
const path = require("node:path");

const PROGRAMS = {
  "darwin-arm64": "darwin-arm64/pkscan",
  "darwin-x64": "darwin-x64/pkscan",
  "linux-arm64": "linux-arm64/pkscan",
  "linux-x64": "linux-x64/pkscan",
  // Windows on ARM runs the program for x64 as well.
  "win32-arm64": "windows-x64/pkscan.exe",
  "win32-x64": "windows-x64/pkscan.exe",
};

// 2 means that nothing was checked, as in the program itself.
function fail(message) {
  console.error(`error: ${message}`);
  process.exit(2);
}

const program = PROGRAMS[`${process.platform}-${process.arch}`];
if (!program) {
  fail(`There is no build of pkscan for ${process.platform} on ${process.arch}`);
}

const { status, signal, error } = spawnSync(
  path.join(__dirname, "..", "programs", program),
  process.argv.slice(2),
  { stdio: "inherit" },
);
if (error) {
  fail(`pkscan could not be started: ${error.message}`);
}
if (signal) {
  process.kill(process.pid, signal);
}
process.exit(status ?? 2);
