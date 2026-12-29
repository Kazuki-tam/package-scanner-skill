"use strict";
var __importDefault = (this && this.__importDefault) || function (mod) {
    return (mod && mod.__esModule) ? mod : { "default": mod };
};
Object.defineProperty(exports, "__esModule", { value: true });
exports.MAX_FILE_BYTES = void 0;
exports.readText = readText;
exports.resolveRealPath = resolveRealPath;
const node_fs_1 = __importDefault(require("node:fs"));
/** The service takes 12 MB for all files of a scan together. */
exports.MAX_FILE_BYTES = 12 * 1024 * 1024;
/**
 * Reads a regular file of a size the service can take. The size is asked of the file that is
 * open, so it is the size of what is read.
 */
function readText(filePath) {
    const descriptor = node_fs_1.default.openSync(filePath, node_fs_1.default.constants.O_RDONLY | node_fs_1.default.constants.O_NONBLOCK);
    try {
        const stats = node_fs_1.default.fstatSync(descriptor);
        if (!stats.isFile()) {
            throw new Error(`Not a regular file: ${filePath}`);
        }
        if (stats.size > exports.MAX_FILE_BYTES) {
            throw new Error(`File is larger than the limit of ${exports.MAX_FILE_BYTES / 1024 / 1024} MB: ${filePath}`);
        }
        const content = node_fs_1.default.readFileSync(descriptor);
        // PowerShell on Windows can write the output of a command in UTF-16. Its mark tells.
        const isUtf16 = content[0] === 0xff && content[1] === 0xfe;
        return isUtf16 ? content.toString("utf16le", 2) : content.toString("utf8");
    }
    finally {
        node_fs_1.default.closeSync(descriptor);
    }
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
