//! What the application reads of the system: the memory it uses
//! (`Windows.System.MemoryManager`) and the folders of its data
//! (`Windows.Storage.ApplicationData`).

/// Mebibytes of a number of bytes, rounded down.
pub fn mebibytes(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

#[cfg(windows)]
pub(crate) use imp::local_folder;
#[cfg(windows)]
pub use imp::{app_memory_usage, app_memory_usage_limit};

#[cfg(windows)]
mod imp {
    use crate::interop::win_rt::{factory, take_string};
    use crate::interop::{
        IApplicationDataStatics, IInspectable, IMemoryManagerStatics, IStorageItem,
    };
    use ferroui_microcom::ComPtr;
    use std::path::PathBuf;

    fn memory_manager() -> Option<ComPtr<IMemoryManagerStatics>> {
        factory::<IMemoryManagerStatics>("Windows.System.MemoryManager").ok()
    }

    /// `MemoryManager.AppMemoryUsage`: the bytes of memory the application
    /// uses, as the system counts them against its limit (the 1024 MiB of
    /// an application on an Xbox, the GPU's memory included).
    pub fn app_memory_usage() -> Option<u64> {
        memory_manager()?.app_memory_usage().ok()
    }

    /// `MemoryManager.AppMemoryUsageLimit`.
    pub fn app_memory_usage_limit() -> Option<u64> {
        memory_manager()?.app_memory_usage_limit().ok()
    }

    fn path_of(folder: Option<ComPtr<IInspectable>>) -> Option<PathBuf> {
        let item = folder?.cast::<IStorageItem>().ok()?;
        let path = take_string(item.path().ok()?);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }

    fn application_data() -> Option<ComPtr<crate::interop::IApplicationData>> {
        factory::<IApplicationDataStatics>("Windows.Storage.ApplicationData")
            .ok()?
            .current()
            .ok()
            .flatten()
    }

    /// `ApplicationData.Current.LocalFolder`: the `LocalState` folder of the
    /// package, which Device Portal's file explorer shows.
    pub(crate) fn local_folder() -> Option<PathBuf> {
        path_of(application_data()?.local_folder().ok().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mebibytes_round_down() {
        assert_eq!(0, mebibytes(1024 * 1024 - 1));
        assert_eq!(1, mebibytes(1024 * 1024));
        assert_eq!(1024, mebibytes(1 << 30));
    }
}
