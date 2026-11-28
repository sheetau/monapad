#![windows_subsystem = "windows"]

use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs, io,
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf},
};
use windows_sys::Win32::{
    Foundation::GENERIC_READ,
    Storage::FileSystem::{
        DELETE, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
        FileDispositionInfo, SetFileInformationByHandle,
    },
};

// Paths, lengths and SHA-256 digests of the files distributed with Monapad 1.5.0.
// The installer replaces Monapad.exe itself and owns the new uninstaller.
const LEGACY_FILES: &str = include_str!("../../assets/legacy-1.5-files.tsv");

fn ordinary_path(root: &Path, relative: &Path) -> bool {
    const REPARSE_POINT: u32 = 0x400;
    let mut path = root.to_owned();
    for component in relative.components() {
        let Component::Normal(part) = component else {
            return false;
        };
        path.push(part);
        if !fs::symlink_metadata(&path).is_ok_and(|m| m.file_attributes() & REPARSE_POINT == 0) {
            return false;
        }
    }
    true
}

fn remove_matching_file(path: &Path, size: u64, expected: &str) -> io::Result<bool> {
    let mut input = fs::File::options()
        .access_mode(GENERIC_READ | DELETE)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    if input.metadata()?.len() != size {
        return Ok(false);
    }
    let mut digest = Sha256::new();
    io::copy(&mut input, &mut digest)?;
    if format!("{:x}", digest.finalize()) != expected {
        return Ok(false);
    }
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    // Delete through the handle we hashed while it denies writes and renames.
    let result = unsafe {
        SetFileInformationByHandle(
            input.as_raw_handle(),
            FileDispositionInfo,
            (&raw const disposition).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(true)
}

fn retire(root: &Path) {
    if !root.is_absolute() || !root.join("Monapad.exe").is_file() {
        return;
    }
    let mut directories = BTreeSet::new();
    for line in LEGACY_FILES.lines() {
        let mut fields = line.splitn(3, '\t');
        let digest = fields.next().expect("bundled digest");
        let size = fields
            .next()
            .expect("bundled size")
            .parse()
            .expect("file size");
        let relative = Path::new(fields.next().expect("bundled path"));
        let path = root.join(relative);
        if ordinary_path(root, relative)
            && remove_matching_file(&path, size, digest).unwrap_or(false)
        {
            directories.extend(
                relative
                    .ancestors()
                    .skip(1)
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(Path::to_owned),
            );
        }
    }
    for relative in directories.into_iter().rev() {
        if ordinary_path(root, &relative) {
            let _ = fs::remove_dir(root.join(relative)); // Windows only removes an empty directory.
        }
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    match (args.next(), args.next(), args.next()) {
        (Some(root), None, None) => retire(&PathBuf::from(root)),
        (Some(flag), Some(root), None) if flag == "--launch-installed" => {
            use std::os::windows::ffi::OsStrExt;
            unsafe extern "C" {
                fn launch_installed_as_desktop_user(path: *const u16) -> bool;
            }
            let executable = PathBuf::from(root).join("Monapad.exe");
            let path: Vec<_> = executable.as_os_str().encode_wide().chain([0]).collect();
            if !executable.is_absolute()
                || !unsafe { launch_installed_as_desktop_user(path.as_ptr()) }
            {
                std::process::exit(1);
            }
        }
        _ => std::process::exit(2),
    }
}
