import http from "node:http";
import https from "node:https";
import { URL } from "node:url";

import type { JsonObject, JsonValue } from "./types";

/** Far more than a report of the largest lockfile the service takes. */
const MAX_RESPONSE_BYTES = 64 * 1024 * 1024;
const MAX_ERROR_TEXT_LENGTH = 2000;

/** The answer of a failed request goes to the terminal, where control characters can rewrite it. */
function toErrorText(body: string): string {
  // oxlint-disable-next-line no-control-regex
  const text = body.replace(/[\u0000-\u0008\u000b-\u001f\u007f-\u009f]/g, "");
  return text.length > MAX_ERROR_TEXT_LENGTH ? `${text.slice(0, MAX_ERROR_TEXT_LENGTH)}…` : text;
}

export function requestJson(
  method: string,
  urlString: string,
  options: { payload?: JsonObject; timeout?: number } = {},
): Promise<JsonValue> {
  return new Promise((resolveResult, rejectResult) => {
    const timeoutMs = (options.timeout ?? 120) * 1000;
    let deadline: ReturnType<typeof setTimeout> | undefined;
    const resolve = (value: JsonValue): void => {
      clearTimeout(deadline);
      resolveResult(value);
    };
    const reject = (error: Error): void => {
      clearTimeout(deadline);
      rejectResult(error);
    };

    const url = new URL(urlString);
    const transport = url.protocol === "https:" ? https : http;
    const body = options.payload === undefined ? null : JSON.stringify(options.payload);
    const headers: Record<string, string | number> = { Accept: "application/json" };

    if (body !== null) {
      headers["Content-Type"] = "application/json";
      headers["Content-Length"] = Buffer.byteLength(body);
    }

    const req = transport.request(
      url,
      {
        method,
        headers,
      },
      (res) => {
        const chunks: Buffer[] = [];
        let received = 0;

        res.on("data", (chunk: Buffer | string) => {
          const buffer = typeof chunk === "string" ? Buffer.from(chunk) : chunk;
          received += buffer.length;

          if (received > MAX_RESPONSE_BYTES) {
            req.destroy(new Error("Response is larger than the limit of 64 MB"));
            return;
          }
          chunks.push(buffer);
        });

        // Ended while the body was still coming in, for example by the deadline above.
        res.on("error", (error: Error) => {
          reject(new Error(`Request failed: ${error.message}`));
        });

        res.on("end", () => {
          const rawBody = Buffer.concat(chunks).toString("utf8");
          const statusCode = res.statusCode ?? 0;

          if (statusCode < 200 || statusCode >= 300) {
            reject(
              new Error(
                `HTTP ${statusCode}: ${toErrorText(rawBody) || res.statusMessage || "Request failed"}`,
              ),
            );
            return;
          }

          if (!rawBody) {
            resolve(null);
            return;
          }

          try {
            resolve(JSON.parse(rawBody) as JsonValue);
          } catch (error) {
            const message = error instanceof Error ? error.message : String(error);
            reject(new Error(`Response was not valid JSON: ${message}`));
          }
        });
      },
    );

    // The timeout of the socket only counts the time without data, so an answer that comes in
    // slowly could go on for ever. This one ends the whole request.
    deadline = setTimeout(() => {
      req.destroy(new Error("Request timed out"));
    }, timeoutMs);

    req.on("error", (error: Error) => {
      reject(new Error(`Request failed: ${error.message}`));
    });

    req.setTimeout(timeoutMs, () => {
      req.destroy(new Error("Request timed out"));
    });

    if (body !== null) {
      req.write(body);
    }

    req.end();
  });
}
