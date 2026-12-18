//! Tauri commands, grouped by responsibility. Each returns a public DTO or a
//! `BackendError`, which Tauri serializes as the rejection value.

pub mod animation;
pub mod backend;
pub mod clipboard;
pub mod github;
pub mod map;
pub mod soundings;
pub mod stations;
pub mod updater;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedJson<T>(pub std::sync::Arc<T>);

impl<T> std::ops::Deref for SharedJson<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: serde::Serialize> serde::Serialize for SharedJson<T> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.serialize(serializer)
    }
}
