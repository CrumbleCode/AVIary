//! AVIary engine. No UI code lives here; the CLI and the Tauri app are thin layers on top.

/// The application's code name, used for data folders such as `%LOCALAPPDATA%\aviary`.
pub const APP_ID: &str = "aviary";

/// Version of the engine, taken from the workspace.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_id_is_lowercase() {
        assert_eq!(APP_ID, APP_ID.to_lowercase());
    }
}
