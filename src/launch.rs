use std::{
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
};
use windows::Win32::System::SystemInformation::{GetSystemDirectoryW, GetWindowsDirectoryW};

#[derive(Clone, Copy)]
pub enum Target {
    Explorer,
    System(&'static str),
}

impl Target {
    pub fn path(self) -> io::Result<PathBuf> {
        let mut buf = [0u16; 260];
        // SAFETY: Both APIs get the actual writable buffer length from the slice.
        let (len, name) = unsafe {
            match self {
                Self::Explorer => (GetWindowsDirectoryW(Some(&mut buf)), "explorer.exe"),
                Self::System(name) => (GetSystemDirectoryW(Some(&mut buf)), name),
            }
        };
        if len == 0 {
            return Err(io::Error::last_os_error());
        }
        if len as usize >= buf.len() {
            return Err(io::Error::other("系统目录路径太长"));
        }
        let dir = PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        Ok(dir.join(name))
    }

    #[cfg(test)]
    pub fn start(self) -> io::Result<()> {
        start_path(&self.path()?)
    }
}

pub fn start_path(path: &Path) -> io::Result<()> {
    // These are absolute system executable paths. Never search the working directory.
    if !path.is_absolute() {
        return Err(io::Error::other("需要绝对路径"));
    }
    if crate::discovery::is_shortcut(path) {
        use std::os::windows::ffi::OsStrExt;
        use windows::{
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
            core::{PCWSTR, w},
        };
        return crate::discovery::with_link(path, |link| {
            let wide: Vec<_> = link.path.as_os_str().encode_wide().chain([0]).collect();
            // SAFETY: link is validated; use the original .lnk to preserve arguments,
            // working directory and Shell flags. No command line is reconstructed.
            let result = unsafe {
                ShellExecuteW(
                    None,
                    w!("open"),
                    PCWSTR(wide.as_ptr()),
                    PCWSTR::null(),
                    PCWSTR::null(),
                    SW_SHOWNORMAL,
                )
            };
            if result.0 as isize > 32 {
                Ok(())
            } else {
                Err(io::Error::other(format!(
                    "无法打开快捷方式（{}）",
                    result.0 as isize
                )))
            }
        });
    }
    // Windows closes the process handle on drop; the launched app runs independently.
    Command::new(path).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_system_directories_without_searching_path() {
        for target in [Target::Explorer, Target::System("calc.exe")] {
            assert!(target.path().unwrap().is_absolute());
        }
        assert!(start_path(Path::new("calc.exe")).is_err());
    }

    #[test]
    fn missing_target_returns_error() {
        assert!(
            Target::System("winlaunchr-missing-fixture-31825.exe")
                .start()
                .is_err()
        );
    }
}
