use alloc::borrow::ToOwned;
use alloc::string::String;
use alloc::vec::Vec;

use super::zfs::{Dir, File};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FsError {
    NotMounted,
    NotFound,
    InvalidPath,
    Storage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub kind: EntryKind,
    pub size: usize,
}

pub fn is_mounted() -> bool {
    super::zfs::is_mounted()
}

pub fn normalize_path(path: &str, current_directory: &str) -> Result<String, FsError> {
    if path.as_bytes().contains(&0) || !current_directory.starts_with('/') {
        return Err(FsError::InvalidPath);
    }

    let absolute_path = if path.starts_with('/') {
        path.to_owned()
    } else {
        let mut absolute_path = current_directory.to_owned();
        if !absolute_path.ends_with('/') {
            absolute_path.push('/');
        }
        absolute_path.push_str(path);
        absolute_path
    };

    let mut components: Vec<&str> = Vec::new();
    for component in absolute_path.split('/') {
        match component {
            "" | "." => {}
            ".." => {
                components.pop();
            }
            component => components.push(component),
        }
    }

    let mut normalized = String::from("/");
    for (index, component) in components.iter().enumerate() {
        if index != 0 {
            normalized.push('/');
        }
        normalized.push_str(component);
    }
    Ok(normalized)
}

pub fn list(path: &str, current_directory: &str) -> Result<Vec<DirectoryEntry>, FsError> {
    ensure_mounted()?;
    let path = normalize_path(path, current_directory)?;
    let directory = Dir::open(&path).ok_or(FsError::NotFound)?;
    Ok(directory
        .read()
        .map(|entry| DirectoryEntry {
            name: entry.name(),
            kind: if entry.is_dir() {
                EntryKind::Directory
            } else {
                EntryKind::File
            },
            size: entry.size() as usize,
        })
        .collect())
}

pub fn read_file(path: &str, current_directory: &str) -> Result<Vec<u8>, FsError> {
    ensure_mounted()?;
    let path = normalize_path(path, current_directory)?;
    let file = File::open(&path).ok_or(FsError::NotFound)?;
    let mut contents = alloc::vec![0; file.size()];
    let bytes_read = file.read(&mut contents);
    contents.truncate(bytes_read);
    Ok(contents)
}

pub fn write_file(path: &str, current_directory: &str, contents: &[u8]) -> Result<(), FsError> {
    ensure_mounted()?;
    let path = normalize_path(path, current_directory)?;
    let mut file = match File::open(&path) {
        Some(file) => file,
        None => File::create(&path).ok_or(FsError::NotFound)?,
    };
    file.write(contents).map_err(|_| FsError::Storage)
}

pub fn create_directory(path: &str, current_directory: &str) -> Result<(), FsError> {
    ensure_mounted()?;
    let path = normalize_path(path, current_directory)?;
    Dir::create(&path).map(|_| ()).ok_or(FsError::Storage)
}

pub fn delete(path: &str, current_directory: &str) -> Result<(), FsError> {
    ensure_mounted()?;
    let path = normalize_path(path, current_directory)?;
    if path == "/" {
        return Err(FsError::InvalidPath);
    }
    if let Some(directory) = Dir::open(&path) {
        if directory.read().next().is_some() {
            return Err(FsError::Storage);
        }
        Dir::delete(&path).map_err(|_| FsError::Storage)
    } else {
        File::delete(&path).map_err(|_| FsError::Storage)
    }
}

fn ensure_mounted() -> Result<(), FsError> {
    is_mounted().then_some(()).ok_or(FsError::NotMounted)
}

#[cfg(test)]
mod tests {
    use super::{normalize_path, FsError};

    #[test]
    fn normalizes_relative_absolute_and_parent_paths() {
        assert_eq!(
            normalize_path("../docs/./readme", "/home/user").unwrap(),
            "/home/docs/readme"
        );
        assert_eq!(
            normalize_path("/var//log/..", "/home/user").unwrap(),
            "/var"
        );
        assert_eq!(normalize_path("../../..", "/").unwrap(), "/");
    }

    #[test]
    fn rejects_invalid_current_directories_and_nul_bytes() {
        assert_eq!(
            normalize_path("file", "relative"),
            Err(FsError::InvalidPath)
        );
        assert_eq!(normalize_path("bad\0path", "/"), Err(FsError::InvalidPath));
    }
}
