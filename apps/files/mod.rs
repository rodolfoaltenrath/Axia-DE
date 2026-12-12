//! Arquivos: one Rust application and filesystem service for browser and dialogs.
mod address;
mod art;
mod compat;
mod details;
mod external;
mod ffi;
mod model;
mod native;
mod native_app;
mod native_resources;
pub use axia_fs::operations;
mod pdf_thumbnails;
pub use axia_fs::policy;
mod skin;
mod thumbnails;
pub use axia_fs::trash;
mod udisks;
mod ui;
mod video_thumbnails;
mod volumes;

pub use native_app::FilesView;
pub use ffi::{bind_native_appearance, Appearance};
pub use external::{prepare as prepare_external_dialog, uris as external_dialog_uris};
pub use model::natural_cmp;
pub use native_resources::discard_result as discard_native_result;

/// Start and collect volume jobs without the shell's JavaScript transport.
pub fn start_volume(action: &str, device: &str) -> serde_json::Value {
    ffi::request(&serde_json::json!({"op":"volumeStart","action":action,"device":device}))
}
pub fn poll_volume(job: u64) -> serde_json::Value {
    ffi::request(&serde_json::json!({"op":"volumePoll","job":job}))
}
pub fn abandon_volume(job: u64) { udisks::abandon(job); }
pub fn volume_ready(job: u64) -> bool { udisks::ready(job) }
pub fn volume_wake_fd() -> i32 { udisks::wake_fd() }
pub fn volume_wake_ack() { udisks::wake_ack(); }

pub use axia_fs::{io_error, Result};

mod network;

#[cfg(test)]
mod tests;

/// App icon for the native shell; shares Files' authored geometry.
pub fn native_icon(size: f64) -> serde_json::Value {
    fn convert(value: &mut serde_json::Value) {
        if let Some(object) = value.as_object_mut() {
            if let Some(kind) = object.remove("type") {
                object.insert("kind".into(), kind);
            }
            if let Some(text) = object.remove("text") {
                object.insert("label".into(), text);
            }
            if let Some(children) = object.get_mut("children").and_then(|v| v.as_array_mut()) {
                for child in children {
                    convert(child);
                }
            }
        }
    }
    let mut tree = ui::icon("files", size);
    convert(&mut tree);
    tree
}
