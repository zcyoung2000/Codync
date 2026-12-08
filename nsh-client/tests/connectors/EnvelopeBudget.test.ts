import { Buffer } from "buffer";
import { expect, test } from "nsh/test";
import { importConnectorRequest } from "../../src/features/extensions/connectors";

test("valid MCP JSON and per-field sizes still refuse an oversized escaped command envelope", () => {
  const env = { ONE: "\\".repeat(4000), TWO: "\\".repeat(4000), THREE: "\\".repeat(4000), FOUR: "\\".repeat(3900) };
  const raw = JSON.stringify({ command: "node", env });
  expect(Buffer.byteLength(raw, "utf8") <= 32_000).toBe(true);
  expect(Object.values(env).every(value => Buffer.byteLength(value, "utf8") <= 4096)).toBe(true);
  expect(Buffer.byteLength(JSON.stringify({ config: raw }), "utf8") > 60 * 1024).toBe(true);
  let failure = "";
  try { importConnectorRequest(raw); } catch (error) { failure = error instanceof Error ? error.message : String(error); }
  expect(failure).toContain("60 KiB");
});
