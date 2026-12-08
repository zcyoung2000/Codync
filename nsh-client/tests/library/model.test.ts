import { expect, test } from "nsh/test";
import { EventCursor, dateGroup, parseCard, parseList, parseWindow, renameBody } from "../../src/features/library/model";
import { DocumentLease, STATIC_POLICY, safeHTML } from "../../src/features/library/safe-html";
import { ARTIFACT_ID, BOT, HTML, SESSION, artifact, attachment, card, fileRow } from "./fixtures";

test("parses real Library kinds with stable entry/file identities and newest ordering", () => {
  const current = artifact();
  const items = parseList({ items: [fileRow(attachment()), { kind: "artifact", at: current.updatedAt, artifact: current }] }, BOT);
  expect(items.map(item => item.kind)).toEqual(["artifact", "attachment"]);
  expect(items[1].key).toContain("user_entry");
  expect(() => parseList({ items: [fileRow(attachment()), fileRow(attachment())] }, BOT)).toThrow();
  expect(() => parseList({ items: [{ kind: "artifact", at: current.updatedAt, artifact: { ...current, botId: "other_bot" } }] }, BOT)).toThrow();
});

test("accepts routine cards but rejects another Bot, removed, user or unfinished messages", () => {
  expect(parseCard(card(), BOT).artifactId).toBe(ARTIFACT_ID);
  expect(() => parseCard(card({ botId: "other_bot" }), BOT)).toThrow();
  expect(() => parseCard(card({ kind: "user" }), BOT)).toThrow();
  expect(() => parseCard(card({ data: { final: false } }), BOT)).toThrow();
  expect(() => parseCard(card({ data: { final: true, removed: true } }), BOT)).toThrow();
});

test("title follows the official 200 byte limit and rejects control characters", () => {
  expect(renameBody(artifact(), "  New title  ").title).toBe("New title");
  expect(() => renameBody(artifact(), "中".repeat(67))).toThrow();
  expect(() => renameBody(artifact(), "bad\nname")).toThrow();
  expect(() => renameBody(artifact(), "   ")).toThrow();
});

test("groups dates at local calendar boundaries", () => {
  const now = new Date(2026, 11, 7, 12).getTime();
  expect(dateGroup(new Date(2026, 11, 7, 0).getTime(), now)).toBe("今天");
  expect(dateGroup(new Date(2026, 11, 6, 12).getTime(), now)).toBe("昨天");
  expect(dateGroup(new Date(2026, 11, 1, 12).getTime(), now)).toBe("最近七天");
  expect(dateGroup(new Date(2026, 10, 30, 12).getTime(), now)).toBe("更早");
});

test("consumes a bounded real event window, deduplicates replay and detects gaps", () => {
  const cursor = new EventCursor();
  const frame = parseWindow({ session: SESSION, through: 1, records: [{ sequence: 1, kind: "artifact", botId: BOT, artifact: artifact() }] });
  expect(cursor.consume(frame, BOT).artifacts.length).toBe(1);
  expect(cursor.consume(frame, BOT)).toEqual({ reset: false, artifacts: [] });
  expect(cursor.consume(parseWindow({ session: SESSION, through: 3, records: [{ sequence: 3, kind: "files", botId: BOT }] }), BOT).reset).toBe(true);
  expect(() => cursor.consume(frame, BOT)).toThrow();
  expect(() => parseWindow({ session: SESSION, through: 2, records: [{ sequence: 1, kind: "files", botId: BOT }] })).toThrow();
  expect(() => parseWindow({ session: SESSION, through: 129, records: Array.from({ length: 129 }, (_, index) => ({ sequence: index + 1, kind: "files", botId: BOT })) })).toThrow();
});

test("wraps actual HTML in one opaque inert frame with a restrictive inherited policy", () => {
  const attack = '</iframe><script src="https://evil.invalid/a.js"></script><img src="file:///secret">';
  const page = safeHTML(attack);
  expect(page).toContain(STATIC_POLICY);
  expect(page).toContain('sandbox="" inert tabindex="-1"');
  expect(page).toContain("pointer-events:none");
  expect(page).toContain("&lt;/iframe&gt;&lt;script");
  expect((page.match(/<iframe /g) ?? []).length).toBe(1);
  expect(page).not.toContain(attack);
  expect(() => safeHTML(HTML, Number.NaN)).toThrow();
  expect(() => safeHTML("x".repeat(5 * 1024 * 1024 + 1))).toThrow();
});

test("old WebView callbacks cannot certify a new document or access a disposed row", () => {
  const expected = { artifact: artifact(), html: HTML };
  let current = expected;
  const lease = new DocumentLease(expected, () => current);
  expect(lease.accepts()).toBe(true);
  current = { ...expected, artifact: { ...expected.artifact, rev: 2, title: "Renamed" } };
  expect(lease.accepts()).toBe(false);
  let accessed = false;
  const disposed = new DocumentLease(expected, () => { accessed = true; return expected; });
  disposed.dispose();
  expect(disposed.accepts()).toBe(false);
  expect(accessed).toBe(false);
});
