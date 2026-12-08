//! Plugin plumbing that needs no Servo: manifests, folder scan, path resolution, CSP and a
//! change watcher. The overlay host and `axidps plugin check/preview` share it.

pub mod files;
pub mod hotkey;
pub mod index;
pub mod install;
pub mod keys;
pub mod logline;
pub mod manifest;
pub mod pack;
pub mod scan;
pub mod serve;
pub mod sign;
pub mod theme;
pub mod tree;
pub mod trust;
pub mod watch;

/// The manifest's file name inside a plugin folder.
pub const MANIFEST_FILE: &str = "axidps-plugin.json";
/// The oldest `api` this build still loads. Raised only after that api was deprecated for at
/// least one release of a newer one (docs/plugins/README.md, "API versions").
pub const MIN_API: u32 = 1;
/// The newest `api` this build loads. A newer axidps may add an api without dropping this one.
pub const MAX_API: u32 = 2;

/// Shown for a plugin whose `api` is newer than [`MAX_API`].
pub const NEEDS_NEWER: &str = "needs a newer axidps";
/// Shown for a plugin whose `api` is older than [`MIN_API`].
pub const API_TOO_OLD: &str = "made for an older axidps";

/// Whether this build loads plugins written for `api`.
pub fn api_supported(api: u32) -> bool {
    (MIN_API..=MAX_API).contains(&api)
}

/// Why this build doesn't load a plugin written for `api`, or `None` when it does.
pub fn api_problem(api: u32) -> Option<&'static str> {
    if api > MAX_API {
        Some(NEEDS_NEWER)
    } else if api < MIN_API {
        Some(API_TOO_OLD)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn api_range() {
        assert!(api_supported(MIN_API) && api_supported(MAX_API));
        assert_eq!(api_problem(MAX_API), None);
        assert_eq!(api_problem(MAX_API + 1), Some(NEEDS_NEWER));
        assert_eq!(api_problem(MIN_API - 1), Some(API_TOO_OLD));
    }
}
