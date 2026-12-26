pub mod paths;
pub mod search_index;
pub mod session_manager;

#[cfg(feature = "desktop")]
pub mod terminal;
#[cfg(feature = "desktop")]
pub mod watcher;
