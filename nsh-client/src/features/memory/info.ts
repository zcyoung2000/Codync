export type InfoKind = "harness" | "dreams";
export type InfoPoint = { title: string; detail: string };

export function harnessName(backend: string): string {
  const names: Record<string, string> = {
    claude: "Claude Code", codex: "Codex", gemini: "Gemini CLI", hermes: "Hermes Agent",
    copilot: "Copilot", qwen: "Qwen Code", codebuddy: "CodeBuddy", workbuddy: "WorkBuddy",
  };
  return names[backend] ?? (backend || "Harness");
}

export function harnessInfo(name: string, access: "readable" | "hidden" | "shared"): InfoPoint[] {
  const shared = access === "shared";
  return [
    { title: "它自己的记忆", detail: shared
      ? `${name} 在 Codync 的记忆之外保存笔记，Codync 无法只为一个 Bot 关闭它。`
      : `${name} 在 Codync 的记忆之外保存笔记。默认关闭，这样 Bot 只有一份记忆，你能在这里看到全部内容。` },
    ...(shared ? [{ title: "所有 Bot 共享", detail: `每个运行 ${name} 的 Bot 都会读写同一份笔记；在 Codync 之外使用 ${name} 时也会读写它。` }] : []),
    { title: "可能记住两次", detail: "两份记忆都开启时，Bot 可能把同一件事保存两次；内容变化后，两份记忆也可能不一致。" },
    { title: "忘记的范围", detail: `Bot 在 Codync 中忘记的内容仍可能保留在 ${name} 的笔记里，Codync 无法修改那些笔记。` },
    { title: "在哪里查看", detail: access === "readable" ? `${name} 的笔记会在项目记忆层只读显示。` : `Codync 无法展示这份记忆，请在 ${name} 本身查看。` },
    ...(shared ? [{ title: "如何关闭", detail: `如果 ${name} 自己提供设置，该设置会同时影响所有会话。` }] : []),
  ];
}

export const dreamsInfo: InfoPoint[] = [
  { title: "在聊天间隙整理", detail: "安静五分钟、积累八条消息，或记忆接近满额时，Bot 会读取上次整理以来你说过的话并更新记忆。" },
  { title: "添加与移除", detail: "日志中的 + 是添加的记忆；− 是因过时或移入笔记而移除的内容。Bot 也可以向笔记添加一行。" },
  { title: "只依据你说的话", detail: "新记忆需要依据你亲自输入的内容；粘贴内容、Bot 回复和其他 Bot 的话不算。它不会改写你自己写下的内容；日期过去后可能改成过去时，也会在接近满额时按主题把细节逐字移入笔记，留一行指向该主题。" },
  { title: "独立运行", detail: "整理在与聊天分开的会话里进行，固定检查决定哪些内容可以保存。" },
  { title: "这里是一份记录", detail: "此处只显示整理做了什么。需要更改记忆时，请告诉 Bot。" },
];
