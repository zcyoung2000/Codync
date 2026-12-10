#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Harness,
    Dreams,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Access {
    Readable,
    Hidden,
    Shared,
}

pub(crate) struct Point {
    pub title: &'static str,
    pub detail: String,
}

pub(crate) fn harness_name(backend: &str) -> &str {
    match backend {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "gemini" => "Gemini CLI",
        "hermes" => "Hermes Agent",
        "copilot" => "Copilot",
        "qwen" => "Qwen Code",
        "codebuddy" => "CodeBuddy",
        "workbuddy" => "WorkBuddy",
        other => other,
    }
}

pub(crate) fn harness_points(harness: &str, access: Access) -> Vec<Point> {
    let shared = access == Access::Shared;
    let mut points = vec![Point {
        title: "它自己的记忆",
        detail: if shared {
            format!("{harness} 在 Codync 的记忆之外保存笔记，Codync 无法只为一个 Bot 关闭它。")
        } else {
            format!(
                "{harness} 在 Codync 的记忆之外保存笔记。默认关闭，这样 Bot 只有一份记忆，你能在这里看到全部内容。"
            )
        },
    }];
    if shared {
        points.push(Point {
            title: "所有 Bot 共享",
            detail: format!("每个运行 {harness} 的 Bot 都会读写同一份笔记；在 Codync 之外使用 {harness} 时也会读写它。"),
        });
    }
    points.extend([
        Point { title: "可能记住两次", detail: "两份记忆都开启时，Bot 可能把同一件事保存两次；内容变化后，两份记忆也可能不一致。".into() },
        Point { title: "忘记的范围", detail: format!("Bot 在 Codync 中忘记的内容仍可能保留在 {harness} 的笔记里，Codync 无法修改那些笔记。") },
        Point { title: "在哪里查看", detail: if access == Access::Readable {
            format!("{harness} 的笔记会在项目记忆层只读显示。")
        } else {
            format!("Codync 无法展示这份记忆，请在 {harness} 本身查看。")
        } },
    ]);
    if shared {
        points.push(Point {
            title: "如何关闭",
            detail: format!("如果 {harness} 自己提供设置，该设置会同时影响所有会话。"),
        });
    }
    points
}

pub(crate) fn dreams_points() -> Vec<Point> {
    [
        ("在聊天间隙整理", "安静五分钟、积累八条消息，或记忆接近满额时，Bot 会读取上次整理以来你说过的话并更新记忆。"),
        ("添加与移除", "日志中的 + 是添加的记忆；− 是因过时或移入笔记而移除的内容。Bot 也可以向笔记添加一行。"),
        ("只依据你说的话", "新记忆需要依据你亲自输入的内容；粘贴内容、Bot 回复和其他 Bot 的话不算。它不会改写你自己写下的内容；日期过去后可能改成过去时，也会在接近满额时按主题把细节逐字移入笔记，留一行指向该主题。"),
        ("独立运行", "整理在与聊天分开的会话里进行，固定检查决定哪些内容可以保存。"),
        ("这里是一份记录", "此处只显示整理做了什么。需要更改记忆时，请告诉 Bot。"),
    ].into_iter().map(|(title, detail)| Point { title, detail: detail.into() }).collect()
}
