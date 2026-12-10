//! Explicit, single-use account confirmations bound to the observed login/configuration epoch.
use crate::account_journey::{ConsentKind, Journey};
use codync_nshm::remote::{
    account::Provider,
    runtime::{RemoteOperation, RemoteRuntime},
};
use nsh_base::alert_dialog;
use nsh_core::prelude::*;
#[derive(Clone, Copy)]
pub(crate) enum Intent {
    SignIn(&'static str, Provider),
    Register,
    SignOut,
}
impl Intent {
    fn kind(self) -> ConsentKind {
        match self {
            Self::SignIn(..) => ConsentKind::SignIn,
            Self::Register => ConsentKind::Register,
            Self::SignOut => ConsentKind::SignOut,
        }
    }
    fn labels(
        self,
    ) -> (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ) {
        match self {
            Self::SignIn(label, _) => (
                label,
                "使用系统浏览器登录 Codync",
                "登录并保存此安装会话",
                "此操作将使用系统浏览器。登录过程中会在独立 NSH Keychain 服务保存客户端/会话凭据；设备登记仍需另行确认。",
                "继续登录",
            ),
            Self::Register => (
                "注册此 NSH 设备",
                "将此设备登记到 Codync 账户",
                "登记此 NSH 安装",
                "向当前已登录账户登记此安装的公钥。这不会认领本机 Host、批准手机或证明 iPhone 已互通。",
                "登记此安装",
            ),
            Self::SignOut => (
                "退出并撤销此设备",
                "退出 Codync 账户",
                "退出 Codync 账户",
                "退出会撤销此 NSH 安装的账户设备密钥；已配对的本机手机不会因此自动获得新权限。",
                "退出并撤销",
            ),
        }
    }
}
pub(crate) fn button(
    intent: Intent,
    runtime: RemoteRuntime,
    notice: Signal<String>,
    journey: Signal<Journey>,
) -> impl IntoElement {
    let (label, access, title, description, proceed) = intent.labels();
    let enabled = journey.with(|j| j.can_prompt(&runtime.snapshot(), intent.kind()));
    crate::guarded_action_button(
        label,
        access,
        enabled,
        "请先完成当前账户操作或确认，并核对登录状态。",
        move || {
            let runtime = runtime.clone();
            let original = runtime.snapshot();
            let mut observed = journey.get_untracked();
            let consent = observed.capture(&original, intent.kind());
            journey.set(observed);
            let Some(consent) = consent else {
                notice.set("当前账户状态不允许此操作或已有确认待完成。".into());
                return;
            };
            let description = original
                .user
                .as_ref()
                .map(|u| format!("{description}\n账户标识：{}", u.id))
                .unwrap_or_else(|| description.into());
            spawn(async move {
                let confirmed = alert_dialog()
                    .title(title)
                    .description(description)
                    .cancel("cancel", "取消")
                    .action("proceed", proceed)
                    .show()
                    .await
                    .is_ok_and(|r| r.action.as_deref() == Some("proceed"));
                let current = runtime.snapshot();
                let mut observed = journey.get_untracked();
                let allowed = observed.finish(&consent, &current, confirmed);
                journey.set(observed);
                if !confirmed {
                    notice.set("已取消账户操作，未提交。".into());
                    return;
                }
                if !allowed {
                    notice.set("账户上下文或待处理操作已变化；未提交账户操作。".into());
                    return;
                }
                match intent {
                    Intent::SignIn(_, provider) => crate::submit_remote(
                        runtime,
                        notice,
                        RemoteOperation::BeginSignIn(provider),
                    ),
                    Intent::SignOut => {
                        crate::submit_remote(runtime, notice, RemoteOperation::SignOut)
                    }
                    Intent::Register => match runtime.submit(RemoteOperation::RegisterDevice {
                        name: "Codync NSH on this Mac".into(),
                    }) {
                        Ok(id) => {
                            let mut j = journey.get_untracked();
                            j.track_registration(id, &current);
                            journey.set(j);
                            notice.set("设备登记请求已提交，等待 Cloud 回执。".into());
                        }
                        Err(_) => notice.set("设备登记未入队；请等待当前操作完成。".into()),
                    },
                }
            });
        },
    )
}
