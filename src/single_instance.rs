use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// Held for the lifetime of the process. Dropping it releases the OS lock.
pub struct InstanceLock {
    _file: File,
}

/// Acquires an exclusive advisory lock scoped to one app data directory.
///
/// `Ok(Some(lock))` means this process owns the instance lock, `Ok(None)`
/// means another live process already owns it. Different `ACLIV_APP_DATA_DIR`
/// values remain independent so parallel test/dev instances stay possible.
pub fn acquire_in(dir: &Path) -> io::Result<Option<InstanceLock>> {
    fs::create_dir_all(dir)?;
    let path = dir.join("instance.lock");
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(InstanceLock { _file: file })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

pub fn acquire_app_data() -> io::Result<Option<InstanceLock>> {
    acquire_in(&acliv_core::paths::app_data_dir())
}

#[cfg(test)]
mod tests {
    use super::acquire_in;

    #[test]
    fn lock_is_exclusive_and_released_on_drop() {
        let dir = tempfile::tempdir().expect("temp dir");
        let first = acquire_in(dir.path())
            .expect("first lock")
            .expect("first lock should succeed");
        assert!(matches!(acquire_in(dir.path()), Ok(None)));

        drop(first);
        assert!(matches!(acquire_in(dir.path()), Ok(Some(_))));
    }
}
