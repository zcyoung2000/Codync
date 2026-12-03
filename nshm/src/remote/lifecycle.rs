//! Explicit bind selection for a Host owned by this NSH process.
//! Official Host 2.56.0 accepts only 127.0.0.1 or 0.0.0.0; a particular interface
//! cannot be selected without changing the Host (which this migration does not do).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HostBind {
    #[default]
    Loopback,
    /// One-time user opt-in, never restored from settings or an environment variable.
    PhoneAllInterfaces,
}
impl HostBind {
    pub fn address(self) -> &'static str {
        match self {
            Self::Loopback => "127.0.0.1",
            Self::PhoneAllInterfaces => "0.0.0.0",
        }
    }
}

/// Show in the confirmation before calling Runtime::set_host_bind(PhoneAllInterfaces).
pub const PHONE_ACCESS_CONFIRMATION: &str = "启用手机直连会重启本客户端启动的 Host，并可能中断正在运行的任务。官方 Host 只支持监听 127.0.0.1 或 0.0.0.0；启用后当前 Wi-Fi、有线网和 Tailscale 等所有 IPv4 接口均可连接加密 Channel。手机仍须配对并经你批准，普通 HTTP Bearer API 仍只允许回环访问。关闭手机直连会重启恢复 127.0.0.1；本次选择不跨应用重启保存。";
