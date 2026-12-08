import { Buffer } from "buffer";
import { MAX_ARTIFACT, sameArtifact } from "./model";
import type { Document } from "./io";

export const STATIC_POLICY = "default-src 'none'; script-src 'none'; style-src 'unsafe-inline'; img-src 'none'; font-src 'none'; connect-src 'none'; media-src 'none'; object-src 'none'; frame-src about:; child-src about:; base-uri 'none'; form-action 'none'";

function attribute(value: string): string {
  return value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
}

export function safeHTML(html: string, height = 2400): string {
  if (Buffer.byteLength(html, "utf8") > MAX_ARTIFACT) throw new Error("HTML 超过安全容器内容预算");
  if (!Number.isFinite(height)) throw new Error("HTML 画布高度无效");
  const canvas = Math.max(1200, Math.min(12000, Math.round(height)));
  const page = `<!doctype html><html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${attribute(STATIC_POLICY)}"><meta name="viewport" content="width=device-width,initial-scale=1"></head><body style="margin:0;background:white;color:#171717"><iframe title="Artifact 静态网页" sandbox="" inert tabindex="-1" referrerpolicy="no-referrer" srcdoc="${attribute(html)}" style="display:block;pointer-events:none;border:0;width:100%;height:${canvas}px"></iframe></body></html>`;
  if (page.length > 32 * 1024 * 1024) throw new Error("HTML 容器展开后超过预算");
  return page;
}

export class DocumentLease {
  private alive = true;
  constructor(private expected: Document, private current: () => Document | null) {}
  accepts(): boolean {
    if (!this.alive) return false;
    const document = this.current();
    return !!document && sameArtifact(this.expected.artifact, document.artifact);
  }
  dispose(): void { this.alive = false; }
}
