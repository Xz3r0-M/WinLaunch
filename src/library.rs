//! Local, versioned list. Paths are UTF-16 code units so even non-Unicode Windows names round-trip.
use std::{
    ffi::OsString,
    fs::{self, File},
    io::{self, Write},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW},
    core::PCWSTR,
};

const MAGIC: &[u8] = b"WLR1";
const MAX_BYTES: u64 = 4 * 1024 * 1024;

pub fn location() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| io::Error::other("找不到本地应用数据目录"))?;
    Ok(base.join("WinLaunchR").join("apps.v1"))
}

pub fn supported(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
}

fn storable(path: &Path) -> bool {
    supported(path) || crate::discovery::is_shortcut(path)
}

// Append once, in discovery order. An error aborts the entire save transaction.
pub fn import(items: &mut Vec<PathBuf>, links: Vec<PathBuf>) -> io::Result<()> {
    let mut batch = Vec::new();
    for path in links {
        if !crate::discovery::is_shortcut(&path) || !path.is_file() {
            return Err(io::Error::other("快捷方式已失效，请刷新应用库"));
        }
        if !items
            .iter()
            .chain(&batch)
            .any(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
        {
            batch.push(path);
        }
    }
    if batch.is_empty() {
        return Err(io::Error::other("所选应用已添加"));
    }
    items.extend(batch);
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "应用列表格式有误，未覆盖原文件")
}

pub fn load(path: &Path) -> io::Result<Option<Vec<PathBuf>>> {
    use std::io::Read;
    let file = match File::open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(invalid());
    }
    let mut rest = bytes.strip_prefix(MAGIC).ok_or_else(invalid)?;
    let mut list = Vec::new();
    while !rest.is_empty() {
        let (size, tail) = rest.split_at_checked(2).ok_or_else(invalid)?;
        let n = u16::from_le_bytes([size[0], size[1]]) as usize;
        let (raw, next) = tail.split_at_checked(n * 2).ok_or_else(invalid)?;
        let wide: Vec<_> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|p| u16::from_le_bytes([p[0], p[1]]))
            .collect();
        let item = PathBuf::from(OsString::from_wide(&wide));
        if wide.contains(&0) || !storable(&item) {
            return Err(invalid());
        }
        list.push(item);
        rest = next;
    }
    Ok(Some(list))
}

pub fn save(path: &Path, items: &[PathBuf]) -> io::Result<()> {
    let mut data = MAGIC.to_vec();
    for item in items {
        let units: Vec<_> = item.as_os_str().encode_wide().collect();
        if !storable(item) || units.contains(&0) {
            return Err(invalid());
        }
        let size = u16::try_from(units.len()).map_err(|_| invalid())?;
        data.extend(size.to_le_bytes());
        for unit in units {
            data.extend(unit.to_le_bytes());
        }
        if data.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("应用列表过大"));
        }
    }
    fs::create_dir_all(path.parent().ok_or_else(invalid)?)?;
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = File::options().write(true).create_new(true).open(&tmp)?;
    let result = (|| -> io::Result<()> {
        let written = file.write_all(&data).and_then(|_| file.sync_all());
        drop(file);
        written?;
        let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
        let from = wide(&tmp);
        let to = wide(path);
        // SAFETY: Both buffers are terminated and remain alive until the same-directory move returns.
        unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        }
        .map_err(io::Error::other)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

pub fn add(items: &mut Vec<PathBuf>, path: PathBuf) -> io::Result<()> {
    if !supported(&path) || !path.is_file() {
        return Err(io::Error::other("请选择存在的 .exe 文件"));
    }
    if items
        .iter()
        .any(|p| p.as_os_str().eq_ignore_ascii_case(path.as_os_str()))
    {
        return Err(io::Error::other("该应用已在列表中"));
    }
    items.push(path);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_library_round_trip() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!(
            "wlr-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let store = dir.join("apps.v1");
        let exe = dir.join("中文 应用.EXE");
        fs::write(&exe, b"fixture")?;
        assert!(load(&store)?.is_none());
        let mut list = Vec::new();
        add(&mut list, exe.clone())?;
        assert!(add(&mut list, exe.clone()).is_err());
        assert!(add(&mut list, dir.join("missing.exe")).is_err());
        save(&store, &list)?;
        assert_eq!(load(&store)?, Some(list));
        assert!(save(&store, &[PathBuf::from("oops.txt")]).is_err());
        assert_eq!(load(&store)?, Some(vec![exe.clone()]));
        let link = dir.join("示例.lnk");
        fs::write(&link, b"fixture")?;
        let mut mixed = vec![exe.clone()];
        assert!(import(&mut mixed, vec![link.clone(), dir.join("missing.lnk")]).is_err());
        assert_eq!(mixed.len(), 1);
        import(&mut mixed, vec![link.clone(), link.clone()])?;
        assert_eq!(mixed.len(), 2);
        assert!(import(&mut mixed, vec![link.clone()]).is_err());
        save(&store, &mixed)?;
        assert_eq!(load(&store)?, Some(mixed));
        fs::remove_file(link)?;
        save(&store, &[])?;
        assert_eq!(load(&store)?, Some(vec![]));
        assert_eq!(fs::read(&exe)?, b"fixture");
        fs::write(&store, b"WLR1\x08\x00a")?;
        assert!(load(&store).is_err());
        fs::remove_file(store)?;
        fs::remove_file(exe)?;
        fs::remove_dir(dir)
    }
    #[test]
    fn only_absolute_executables() {
        assert!(!supported(Path::new("tool.exe")));
        assert!(!supported(Path::new(r"C:\foo.lnk")));
        assert!(supported(Path::new(r"C:\foo.EXE")));
    }
}
