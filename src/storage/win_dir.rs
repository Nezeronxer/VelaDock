use super::*;
use std::{
    ffi::OsString,
    mem::size_of_val,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
};
use windows::Win32::{
    Foundation::{
        ERROR_INVALID_FUNCTION, ERROR_INVALID_PARAMETER, ERROR_NO_MORE_FILES, ERROR_NOT_SUPPORTED,
        HANDLE,
    },
    Storage::FileSystem::*,
};

// NTFS exposes the file ID in a directory listing, without opening every file for reading.
pub(super) fn entries(path: &Path, visit: &mut Visitor<'_>) -> io::Result<()> {
    let dir = fs::OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY.0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)?;
    if linked(&dir.metadata()?) {
        return Err(io::ErrorKind::Unsupported.into());
    }
    let mut buf = vec![0u64; 8192];
    let mut first = true;
    loop {
        let result = unsafe {
            GetFileInformationByHandleEx(
                HANDLE(dir.as_raw_handle()),
                FileIdBothDirectoryInfo,
                buf.as_mut_ptr().cast(),
                size_of_val(buf.as_slice()) as u32,
            )
        };
        if let Err(e) = result {
            let win32 = |code: windows::Win32::Foundation::WIN32_ERROR| {
                windows::core::HRESULT::from_win32(code.0) == e.code()
            };
            if win32(ERROR_NO_MORE_FILES) {
                return Ok(());
            }
            if first
                && [
                    ERROR_INVALID_FUNCTION,
                    ERROR_INVALID_PARAMETER,
                    ERROR_NOT_SUPPORTED,
                ]
                .into_iter()
                .any(win32)
            {
                return basic(path, visit);
            }
            return Err(io::Error::other(e));
        }
        first = false;
        // DWORDLONG alignment is required for each record. The name follows the header.
        let mut rest = &buf[..];
        loop {
            let bad = || io::Error::from(io::ErrorKind::InvalidData);
            let bytes = size_of_val(rest);
            if bytes < size_of::<FILE_ID_BOTH_DIR_INFO>() {
                return Err(bad());
            }
            let entry = unsafe { &*rest.as_ptr().cast::<FILE_ID_BOTH_DIR_INFO>() };
            let next = entry.NextEntryOffset as usize;
            let n = entry.FileNameLength as usize;
            let limit = if next == 0 { bytes } else { next };
            let start = std::mem::offset_of!(FILE_ID_BOTH_DIR_INFO, FileName);
            if limit > bytes
                || !next.is_multiple_of(8)
                || n == 0
                || !n.is_multiple_of(2)
                || n > limit.saturating_sub(start)
            {
                return Err(bad());
            }
            let name = unsafe {
                std::slice::from_raw_parts(
                    rest.as_ptr().cast::<u8>().add(start).cast::<u16>(),
                    n / 2,
                )
            };
            if name != [46] && name != [46, 46] {
                let flags = entry.FileAttributes;
                if flags & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                    visit(Err(io::ErrorKind::Unsupported.into()))?;
                } else {
                    let length = entry.EndOfFile.max(0) as u64;
                    let length = if flags
                        & (FILE_ATTRIBUTE_SPARSE_FILE.0 | FILE_ATTRIBUTE_COMPRESSED.0)
                        != 0
                    {
                        length.min(entry.AllocationSize.max(0) as u64)
                    } else {
                        length
                    };
                    visit(Ok(Node {
                        path: path.join(OsString::from_wide(name)),
                        folder: flags & FILE_ATTRIBUTE_DIRECTORY.0 != 0,
                        bytes: length,
                        id: entry.FileId as u64,
                    }))?;
                }
            }
            if next == 0 {
                break;
            }
            rest = &rest[next / 8..];
        }
    }
}
