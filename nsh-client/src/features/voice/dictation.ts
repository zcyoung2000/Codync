export interface DraftIdentity {
  key: string;
  revision: number;
  text: string;
  enabled: boolean;
}

export interface DictationBinding {
  read(): DraftIdentity;
  replace(expected: DraftIdentity, text: string): DraftIdentity | null;
}

export interface Recognition {
  on(event: "start", listener: () => void): () => void;
  on(event: "result", listener: (result: { text: string; isFinal: boolean }) => void): () => void;
  on(event: "end", listener: (end: { text: string; error?: string | null }) => void): () => void;
  stop(): void;
  abort(): void;
}

export interface SpeechPort {
  available(): Promise<boolean>;
  start(options?: { lang?: string; interim?: boolean }): Recognition;
}

const errorLabels: Record<string, string> = {
  "not-allowed": "系统未允许麦克风或语音识别。", "no-speech": "没有识别到语音。", "audio-capture": "麦克风不可用或已被占用。",
  network: "识别服务连接中断。", "language-not-supported": "不支持所选语言。", unavailable: "此平台没有可用的语音识别。", failed: "语音识别失败。",
};

export class DictationController {
  available = false;
  active = false;
  starting = false;
  notice = "";
  private generation = 0;
  private alive = true;
  private session: Recognition | null = null;
  private unlisten: (() => void)[] = [];
  private expected: DraftIdentity | null = null;

  constructor(private speech: SpeechPort, private binding: DictationBinding, private changed: () => void = () => {}) {}

  async initialize(): Promise<void> {
    const generation = this.generation;
    try { const available = await this.speech.available(); if (this.alive && generation === this.generation) { this.available = available; this.changed(); } }
    catch { if (this.alive) { this.available = false; this.notice = "无法查询语音识别能力。"; this.changed(); } }
  }

  synchronize(): void {
    if (!this.session || !this.expected) return;
    const current = this.binding.read();
    if (!current.enabled || current.key !== this.expected.key || current.revision !== this.expected.revision || current.text !== this.expected.text) {
      this.abort(); this.notice = "输入或聊天目标已变化，已停止听写并保留当前草稿。"; this.changed();
    }
  }

  start(lang?: string): void {
    if (!this.alive || this.session || !this.available) return;
    const initial = this.binding.read();
    if (!initial.enabled) return;
    const generation = ++this.generation;
    this.expected = initial;
    this.starting = true; this.notice = "正在启动听写…";
    const current = () => this.alive && generation === this.generation;
    const accept = (text: string) => {
      if (!current() || !this.expected) return;
      const combined = initial.text + (initial.text && text && !/\s$/.test(initial.text) ? " " : "") + text;
      const next = this.binding.replace(this.expected, combined);
      if (!next) { this.abort(); this.notice = "草稿已变化，未覆盖你的输入。"; this.changed(); return; }
      this.expected = next;
    };
    try {
      this.session = this.speech.start({ ...(lang ? { lang } : {}), interim: true });
      this.unlisten = [
        this.session.on("start", () => { if (current()) { this.starting = false; this.active = true; this.notice = "正在听写，结束后可继续编辑。"; this.changed(); } }),
        this.session.on("result", result => { accept(result.text); }),
        this.session.on("end", end => {
          if (!current()) return;
          if (!end.error) accept(end.text);
          if (!current()) return;
          this.clear(); this.notice = end.error ? errorLabels[end.error] ?? "语音识别中断。" : "听写已结束，草稿尚未发送。"; this.changed();
        }),
      ];
    } catch (failure) { this.clear(); this.notice = failure instanceof Error ? failure.message : String(failure); }
    this.changed();
  }

  stop(): void { this.session?.stop(); }

  abort(): void {
    this.generation++;
    const session = this.session;
    this.clear(); session?.abort(); this.changed();
  }

  private clear(): void {
    for (const unsubscribe of this.unlisten) unsubscribe();
    this.unlisten = []; this.session = null; this.expected = null; this.active = false; this.starting = false;
  }

  dispose(): void { this.alive = false; this.abort(); }
}
