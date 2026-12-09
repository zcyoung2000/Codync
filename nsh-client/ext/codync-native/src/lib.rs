use nsh_core::prelude::*;
use sha2::{Digest, Sha256};
mod bot_file_save;
mod open_artifact;
mod remote_session;
mod save;
mod session;

#[native_module("codync-native")]
fn native(registry: &mut Registry) {
    registry.module::<Bridge>();
    registry.class::<session::Session>();
    registry.class::<remote_session::RemoteSession>();
}

/// Native protocol and integrity helpers. This module exports no UI components.
#[module]
pub struct Bridge;

#[module]
impl Bridge {
    /// The bridge contract version, independent of the Host protocol revision.
    pub fn version() -> String {
        "codync-native/1".into()
    }

    /// SHA-256 of UTF-8 text, computed by the native Rust implementation.
    pub fn digest(text: String) -> String {
        format!("{:x}", Sha256::digest(text.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exports_are_a_documented_session_class_and_helpers_without_ui() {
        let registry = crate::registry();
        let declarations = nsh_core::element::declarations(&registry, &[]);
        for declaration in [
            "export declare class Session",
            "export declare class RemoteSession",
            "configureRemote(body:",
            "startRemote()",
            "readRemote(method:",
            "mutateRemote(action:",
            "constructor()",
            "poll()",
            "command(name: string, payload:",
            "connectorOauth(method: string, body:",
            "routineWebhook(body:",
            "read(method: string, body:",
            "saveArtifact(body:",
            "cancelArtifactSave(requestId:",
            "saveBotFile(body:",
            "cancelBotFileSave(requestId:",
            "openArtifactInBrowser(body:",
            "cancelArtifactOpen(requestId:",
            "Promise<",
            "uploadChunk(body:",
            "bytes: Uint8Array",
            "close(): void",
            "dispose(): void",
        ] {
            assert!(
                declarations.contains(declaration),
                "missing {declaration}: {declarations}"
            );
        }
        assert!(!declarations.contains("ComponentProps"));
        assert!(registry.specs().is_empty());
        assert!(registry.undocumented().is_empty());
        assert_eq!(
            super::Bridge::digest("abc".into()),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        println!("{declarations}");
    }
}
