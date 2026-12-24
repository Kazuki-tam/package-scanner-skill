"use strict";
var __importDefault = (this && this.__importDefault) || function (mod) {
    return (mod && mod.__esModule) ? mod : { "default": mod };
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.readText = readText;
exports.resolveRealPath = resolveRealPath;
const node_fs_1 = __importDefault(require("node:fs"));
function readText(filePath) {
    return node_fs_1.default.readFileSync(filePath, "utf8");
}
/** The file a path leads to once every symbolic link is followed. A path that has none is returned unchanged. */
function resolveRealPath(filePath) {
    try {
        return node_fs_1.default.realpathSync(filePath);
    }
    catch {
        // Reading the file reports what is wrong with the path.
        return filePath;
    }
}
