use nsh_core::prelude::*;

#[cfg(target_os = "macos")]
mod macos;
mod policy;

#[native_module("codync-artifact-view")]
fn native(registry: &mut Registry) {
    registry.module::<ArtifactContainer>();
}

#[module]
pub struct ArtifactContainer;

#[module]
impl ArtifactContainer {
    pub fn available() -> bool {
        cfg!(target_os = "macos")
    }
}

#[native_components(macos)]
fn components(components: &nsh_platform_macos::Components) {
    macos::register(components);
}
