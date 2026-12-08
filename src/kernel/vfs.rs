// NebulaOS - A hobby operating system
// Copyright (C) 2026 NebulaJapanese-1221 <nebulajapanese@gmail.com>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

use core::sync::atomic::{AtomicU32, Ordering};
use alloc::vec::Vec;
use alloc::string::{String, ToString};
use alloc::collections::BTreeMap;
use alloc::boxed::Box;

pub const MAX_PATH_LEN: usize = 4096;
pub const MAX_NAME_LEN: usize = 255;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfsError {
    NotFound,
    NotADirectory,
    IsADirectory,
    AlreadyExists,
    PermissionDenied,
    InvalidPath,
    IoError,
    NoSpace,
    NotImplemented,
    NotEmpty,
}

impl core::fmt::Display for VfsError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            VfsError::NotFound => write!(f, "No such file or directory"),
            VfsError::NotADirectory => write!(f, "Not a directory"),
            VfsError::IsADirectory => write!(f, "Is a directory"),
            VfsError::AlreadyExists => write!(f, "File already exists"),
            VfsError::PermissionDenied => write!(f, "Permission denied"),
            VfsError::InvalidPath => write!(f, "Invalid path"),
            VfsError::IoError => write!(f, "I/O error"),
            VfsError::NoSpace => write!(f, "No space left on device"),
            VfsError::NotImplemented => write!(f, "Not implemented"),
            VfsError::NotEmpty => write!(f, "Directory not empty"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FileType {
    #[default]
    Regular,
    Directory,
    Symlink,
    BlockDevice,
    CharDevice,
    Fifo,
    Socket,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FileStat {
    pub inode: u64,
    pub file_type: FileType,
    pub size: u64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    pub atime: u64,
    pub mtime: u64,
    pub ctime: u64,
    pub blocks: u64,
    pub blksize: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeekFrom {
    Start(u64),
    Current(i64),
    End(i64),
}

pub trait FileSystem: Send + Sync {
    fn name(&self) -> &str;
    fn mount(&mut self, device: Option<*mut dyn BlockDevice>, options: &str) -> Result<(), VfsError>;
    fn unmount(&mut self) -> Result<(), VfsError>;
    fn root_inode(&self) -> u64;
    fn lookup(&self, parent: u64, name: &str) -> Result<u64, VfsError>;
    fn create(&mut self, parent: u64, name: &str, file_type: FileType, mode: u32) -> Result<u64, VfsError>;
    fn remove(&mut self, parent: u64, name: &str) -> Result<(), VfsError>;
    fn rename(&mut self, old_parent: u64, old_name: &str, new_parent: u64, new_name: &str) -> Result<(), VfsError>;
    fn stat(&self, inode: u64) -> Result<FileStat, VfsError>;
    fn read(&self, inode: u64, offset: u64, buf: &mut [u8]) -> Result<usize, VfsError>;
    fn write(&mut self, inode: u64, offset: u64, buf: &[u8]) -> Result<usize, VfsError>;
    fn truncate(&mut self, inode: u64, size: u64) -> Result<(), VfsError>;
    fn readdir(&self, inode: u64, offset: u64, entries: &mut Vec<DirEntry>) -> Result<usize, VfsError>;
    fn mkdir(&mut self, parent: u64, name: &str, mode: u32) -> Result<u64, VfsError>;
    fn rmdir(&mut self, parent: u64, name: &str) -> Result<(), VfsError>;
    fn symlink(&mut self, parent: u64, name: &str, target: &str) -> Result<u64, VfsError>;
    fn readlink(&self, inode: u64) -> Result<String, VfsError>;
    fn sync(&mut self) -> Result<(), VfsError>;
}

pub trait BlockDevice {
    fn read_blocks(&mut self, lba: u64, count: u32, buffer: *mut u8) -> Result<(), VfsError>;
    fn write_blocks(&mut self, lba: u64, count: u32, buffer: *const u8) -> Result<(), VfsError>;
    fn block_size(&self) -> u32;
    fn num_blocks(&self) -> u64;
    fn flush(&mut self) -> Result<(), VfsError>;
}

#[derive(Clone, Debug)]
pub struct DirEntry {
    pub inode: u64,
    pub name: String,
    pub file_type: FileType,
}

impl DirEntry {
    pub fn new(inode: u64, name: String, file_type: FileType) -> Self {
        Self { inode, name, file_type }
    }
}

pub struct VfsMount {
    fs: Box<dyn FileSystem>,
    mount_point: String,
    device: Option<*mut dyn BlockDevice>,
}

impl VfsMount {
    pub fn new(fs: Box<dyn FileSystem>, mount_point: String, device: Option<*mut dyn BlockDevice>) -> Self {
        Self { fs, mount_point, device }
    }

    pub fn fs(&self) -> &dyn FileSystem {
        &*self.fs
    }

    pub fn fs_mut(&mut self) -> &mut dyn FileSystem {
        &mut *self.fs
    }

    pub fn mount_point(&self) -> &str {
        &self.mount_point
    }

    pub fn device(&self) -> Option<*mut dyn BlockDevice> {
        self.device
    }
}

static NEXT_INODE: AtomicU32 = AtomicU32::new(1);

fn allocate_inode() -> u64 {
    NEXT_INODE.fetch_add(1, Ordering::Relaxed) as u64
}

pub struct Vfs {
    mounts: BTreeMap<String, VfsMount>,
    cwd: String,
}

impl Vfs {
    pub fn new() -> Self {
        Self {
            mounts: BTreeMap::new(),
            cwd: String::from("/"),
        }
    }

    pub fn mount(&mut self, mount_point: &str, fs: Box<dyn FileSystem>, device: Option<*mut dyn BlockDevice>, options: &str) -> Result<(), VfsError> {
        let mp = normalize_path(mount_point);
        if self.mounts.contains_key(&mp) {
            return Err(VfsError::AlreadyExists);
        }
        let mut mount = VfsMount::new(fs, mp.clone(), device);
        mount.fs_mut().mount(device, options)?;
        self.mounts.insert(mp, mount);
        Ok(())
    }

    pub fn unmount(&mut self, mount_point: &str) -> Result<(), VfsError> {
        let mp = normalize_path(mount_point);
        if let Some(mut mount) = self.mounts.remove(&mp) {
            mount.fs_mut().unmount()?;
            Ok(())
        } else {
            Err(VfsError::NotFound)
        }
    }

    pub fn set_cwd(&mut self, path: &str) -> Result<(), VfsError> {
        let resolved = self.resolve_path(path)?;
        if self.stat(&resolved)?.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        self.cwd = resolved;
        Ok(())
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    fn find_mount(&self, path: &str) -> Option<(&str, &VfsMount)> {
        let mut best_match = "";
        let mut best_mount = None;
        for (mp, mount) in &self.mounts {
            if path.starts_with(mp) && mp.len() > best_match.len() {
                best_match = mp;
                best_mount = Some(mount);
            }
        }
        best_mount.map(|m| (best_match, m))
    }

    fn find_mount_mut(&mut self, path: &str) -> Option<(&str, &mut VfsMount)> {
        let mut best_match = "";
        let mut best_mount = None;
        for (mp, mount) in &mut self.mounts {
            if path.starts_with(mp) && mp.len() > best_match.len() {
                best_match = mp;
                best_mount = Some(mount);
            }
        }
        best_mount.map(|m| (best_match, m))
    }

    fn resolve_path(&self, path: &str) -> Result<String, VfsError> {
        if !path.starts_with('/') {
            return self.resolve_path(&join_paths(&self.cwd, path));
        }
        Ok(normalize_path(path))
    }

    pub fn stat(&self, path: &str) -> Result<FileStat, VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount(&resolved).ok_or(VfsError::NotFound)?;
        let inode = Self::path_to_inode(mount, &resolved)?;
        mount.fs().stat(inode)
    }

    fn path_to_inode(mount: &VfsMount, path: &str) -> Result<u64, VfsError> {
        let relative = if path == mount.mount_point() || path == "" {
            "/"
        } else {
            &path[mount.mount_point().len()..]
        };
        if relative == "/" || relative.is_empty() {
            return Ok(mount.fs().root_inode());
        }
        let parts: Vec<&str> = relative.trim_start_matches('/').split('/').collect();
        let mut current = mount.fs().root_inode();
        for part in parts {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." {
                if current == mount.fs().root_inode() {
                    continue;
                }
                let stat = mount.fs().stat(current)?;
                if stat.file_type != FileType::Directory {
                    return Err(VfsError::NotADirectory);
                }
                let entries = Self::readdir_internal(mount, current, 0)?;
                let parent = entries.iter().find(|e| e.name == "..").map(|e| e.inode).unwrap_or(mount.fs().root_inode());
                current = parent;
                continue;
            }
            current = mount.fs().lookup(current, part)?;
        }
        Ok(current)
    }

    fn readdir_internal(mount: &VfsMount, inode: u64, offset: u64) -> Result<Vec<DirEntry>, VfsError> {
        let mut entries = Vec::new();
        mount.fs().readdir(inode, offset, &mut entries)?;
        Ok(entries)
    }

    pub fn open(&self, path: &str, flags: u32) -> Result<VfsFile, VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount(&resolved).ok_or(VfsError::NotFound)?;
        let inode = Self::path_to_inode(mount, &resolved)?;
        Ok(VfsFile {
            mount_point: resolved,
            inode,
            offset: 0,
            flags,
        })
    }

    pub fn create(&mut self, path: &str, file_type: FileType, mode: u32) -> Result<u64, VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount_mut(&resolved).ok_or(VfsError::NotFound)?;
        let parent_path = parent_path(&resolved);
        let name = file_name(&resolved).ok_or(VfsError::InvalidPath)?;
        let parent = Self::path_to_inode(mount, &parent_path)?;
        mount.fs_mut().create(parent, name, file_type, mode)
    }

    pub fn mkdir(&mut self, path: &str, mode: u32) -> Result<(), VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount_mut(&resolved).ok_or(VfsError::NotFound)?;
        let parent_path = parent_path(&resolved);
        let name = file_name(&resolved).ok_or(VfsError::InvalidPath)?;
        let parent = Self::path_to_inode(mount, &parent_path)?;
        mount.fs_mut().mkdir(parent, name, mode)?;
        Ok(())
    }

    pub fn remove(&mut self, path: &str) -> Result<(), VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount_mut(&resolved).ok_or(VfsError::NotFound)?;
        let parent_path = parent_path(&resolved);
        let name = file_name(&resolved).ok_or(VfsError::InvalidPath)?;
        let parent = Self::path_to_inode(mount, &parent_path)?;
        mount.fs_mut().remove(parent, name)
    }

    pub fn rename(&mut self, old_path: &str, new_path: &str) -> Result<(), VfsError> {
        let old_resolved = self.resolve_path(old_path)?;
        let new_resolved = self.resolve_path(new_path)?;
        
        // Check if both paths are on the same mount point before borrowing mutably
        let (old_mp, _) = self.find_mount(&old_resolved).ok_or(VfsError::NotFound)?;
        let (new_mp, _) = self.find_mount(&new_resolved).ok_or(VfsError::NotFound)?;
        if old_mp != new_mp {
            return Err(VfsError::InvalidPath);
        }
        
        // Now do the mutable borrow
        let (_, mount) = self.find_mount_mut(&old_resolved).ok_or(VfsError::NotFound)?;
        let old_parent = parent_path(&old_resolved);
        let new_parent = parent_path(&new_resolved);
        let old_name = file_name(&old_resolved).ok_or(VfsError::InvalidPath)?;
        let new_name = file_name(&new_resolved).ok_or(VfsError::InvalidPath)?;
        let old_parent_inode = Self::path_to_inode(mount, &old_parent)?;
        let new_parent_inode = Self::path_to_inode(mount, &new_parent)?;
        mount.fs_mut().rename(old_parent_inode, old_name, new_parent_inode, new_name)
    }

    pub fn readdir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount(&resolved).ok_or(VfsError::NotFound)?;
        let inode = Self::path_to_inode(mount, &resolved)?;
        Self::readdir_internal(mount, inode, 0)
    }

    pub fn symlink(&mut self, target: &str, link_path: &str) -> Result<(), VfsError> {
        let resolved = self.resolve_path(link_path)?;
        let (_, mount) = self.find_mount_mut(&resolved).ok_or(VfsError::NotFound)?;
        let parent_path = parent_path(&resolved);
        let name = file_name(&resolved).ok_or(VfsError::InvalidPath)?;
        let parent = Self::path_to_inode(mount, &parent_path)?;
        mount.fs_mut().symlink(parent, name, target)?;
        Ok(())
    }

    pub fn readlink(&self, path: &str) -> Result<String, VfsError> {
        let resolved = self.resolve_path(path)?;
        let (_, mount) = self.find_mount(&resolved).ok_or(VfsError::NotFound)?;
        let inode = Self::path_to_inode(mount, &resolved)?;
        mount.fs().readlink(inode)
    }

    pub fn sync(&mut self) -> Result<(), VfsError> {
        for (_, mount) in &mut self.mounts {
            mount.fs_mut().sync()?;
        }
        Ok(())
    }
}

impl Default for Vfs {
    fn default() -> Self {
        Self::new()
    }
}

pub struct VfsFile {
    mount_point: String,
    inode: u64,
    offset: u64,
    flags: u32,
}

impl VfsFile {
    pub fn read(&mut self, vfs: &Vfs, buf: &mut [u8]) -> Result<usize, VfsError> {
        let (_, mount) = vfs.find_mount(&self.mount_point).ok_or(VfsError::NotFound)?;
        let n = mount.fs().read(self.inode, self.offset, buf)?;
        self.offset += n as u64;
        Ok(n)
    }

    pub fn write(&mut self, vfs: &mut Vfs, buf: &[u8]) -> Result<usize, VfsError> {
        let (_, mount) = vfs.find_mount_mut(&self.mount_point).ok_or(VfsError::NotFound)?;
        let n = mount.fs_mut().write(self.inode, self.offset, buf)?;
        self.offset += n as u64;
        Ok(n)
    }

    pub fn seek(&mut self, pos: SeekFrom, vfs: &Vfs) -> Result<u64, VfsError> {
        let (_, mount) = vfs.find_mount(&self.mount_point).ok_or(VfsError::NotFound)?;
        let stat = mount.fs().stat(self.inode)?;
        self.offset = match pos {
            SeekFrom::Start(pos) => pos,
            SeekFrom::Current(offset) => {
                if offset >= 0 {
                    self.offset.saturating_add(offset as u64)
                } else {
                    self.offset.saturating_sub((-offset) as u64)
                }
            }
            SeekFrom::End(offset) => {
                if offset >= 0 {
                    stat.size.saturating_add(offset as u64)
                } else {
                    stat.size.saturating_sub((-offset) as u64)
                }
            }
        };
        Ok(self.offset)
    }

    pub fn tell(&self) -> u64 {
        self.offset
    }

    pub fn stat(&self, vfs: &Vfs) -> Result<FileStat, VfsError> {
        let (_, mount) = vfs.find_mount(&self.mount_point).ok_or(VfsError::NotFound)?;
        mount.fs().stat(self.inode)
    }

    pub fn truncate(&mut self, vfs: &mut Vfs, size: u64) -> Result<(), VfsError> {
        let (_, mount) = vfs.find_mount_mut(&self.mount_point).ok_or(VfsError::NotFound)?;
        mount.fs_mut().truncate(self.inode, size)
    }
}

fn normalize_path(path: &str) -> String {
    if path.is_empty() {
        return String::from("/");
    }
    let mut parts = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                if !parts.is_empty() {
                    parts.pop();
                }
            }
            _ => parts.push(part),
        }
    }
    if parts.is_empty() {
        String::from("/")
    } else {
        String::from("/") + &parts.join("/")
    }
}

fn parent_path(path: &str) -> String {
    if path == "/" {
        return String::from("/");
    }
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    if parts.len() <= 1 {
        String::from("/")
    } else {
        String::from("/") + &parts[..parts.len()-1].join("/")
    }
}

fn file_name(path: &str) -> Option<&str> {
    path.trim_end_matches('/').split('/').last().filter(|s| !s.is_empty())
}

fn join_paths(base: &str, relative: &str) -> String {
    if relative.starts_with('/') {
        return relative.to_string();
    }
    if base == "/" {
        String::from("/") + relative
    } else {
        base.to_string() + "/" + relative
    }
}

#[derive(Clone, Debug)]
pub struct RamFs {
    root_inode: u64,
    inodes: BTreeMap<u64, RamInode>,
    next_inode: u64,
}

#[derive(Clone, Debug)]
struct RamInode {
    inode: u64,
    parent: u64,
    name: String,
    file_type: FileType,
    mode: u32,
    data: Vec<u8>,
    children: BTreeMap<String, u64>,
    uid: u32,
    gid: u32,
    atime: u64,
    mtime: u64,
    ctime: u64,
}

impl RamFs {
    pub fn new() -> Self {
        let root_inode = allocate_inode();
        let mut inodes = BTreeMap::new();
        inodes.insert(root_inode, RamInode {
            inode: root_inode,
            parent: root_inode,
            name: String::from("/"),
            file_type: FileType::Directory,
            mode: 0o755,
            data: Vec::new(),
            children: BTreeMap::new(),
            uid: 0,
            gid: 0,
            atime: 0,
            mtime: 0,
            ctime: 0,
        });
        Self {
            root_inode,
            inodes,
            next_inode: root_inode + 1,
        }
    }

    fn allocate_inode(&mut self, parent: u64, name: &str, file_type: FileType, mode: u32) -> u64 {
        let inode = self.next_inode;
        self.next_inode += 1;
        let now = 0;
        self.inodes.insert(inode, RamInode {
            inode,
            parent,
            name: name.to_string(),
            file_type,
            mode,
            data: Vec::new(),
            children: BTreeMap::new(),
            uid: 0,
            gid: 0,
            atime: now,
            mtime: now,
            ctime: now,
        });
        if file_type == FileType::Directory {
            self.inodes.get_mut(&inode).unwrap().children.insert(String::from("."), inode);
            self.inodes.get_mut(&inode).unwrap().children.insert(String::from(".."), parent);
        }
        self.inodes.get_mut(&parent).unwrap().children.insert(name.to_string(), inode);
        inode
    }

    fn get_inode(&self, inode: u64) -> Option<&RamInode> {
        self.inodes.get(&inode)
    }

    fn get_inode_mut(&mut self, inode: u64) -> Option<&mut RamInode> {
        self.inodes.get_mut(&inode)
    }
}

impl FileSystem for RamFs {
    fn name(&self) -> &str {
        "ramfs"
    }

    fn mount(&mut self, _device: Option<*mut dyn BlockDevice>, _options: &str) -> Result<(), VfsError> {
        Ok(())
    }

    fn unmount(&mut self) -> Result<(), VfsError> {
        Ok(())
    }

    fn root_inode(&self) -> u64 {
        self.root_inode
    }

    fn lookup(&self, parent: u64, name: &str) -> Result<u64, VfsError> {
        let parent_inode = self.get_inode(parent).ok_or(VfsError::NotFound)?;
        if parent_inode.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        parent_inode.children.get(name).copied().ok_or(VfsError::NotFound)
    }

    fn create(&mut self, parent: u64, name: &str, file_type: FileType, mode: u32) -> Result<u64, VfsError> {
        if file_type == FileType::Directory {
            return self.mkdir(parent, name, mode);
        }
        let parent_inode = self.get_inode(parent).ok_or(VfsError::NotFound)?;
        if parent_inode.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        if parent_inode.children.contains_key(name) {
            return Err(VfsError::AlreadyExists);
        }
        let inode = self.allocate_inode(parent, name, file_type, mode);
        Ok(inode)
    }

    fn remove(&mut self, parent: u64, name: &str) -> Result<(), VfsError> {
        let parent_inode = self.get_inode_mut(parent).ok_or(VfsError::NotFound)?;
        if parent_inode.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        let inode = parent_inode.children.remove(name).ok_or(VfsError::NotFound)?;
        let child = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        if child.file_type == FileType::Directory && !child.children.is_empty() {
            return Err(VfsError::NotEmpty);
        }
        self.inodes.remove(&inode);
        Ok(())
    }

    fn rename(&mut self, old_parent: u64, old_name: &str, new_parent: u64, new_name: &str) -> Result<(), VfsError> {
        let old_parent_inode = self.get_inode_mut(old_parent).ok_or(VfsError::NotFound)?;
        let inode = old_parent_inode.children.remove(old_name).ok_or(VfsError::NotFound)?;
        let mut child = self.inodes.remove(&inode).ok_or(VfsError::NotFound)?;
        child.name = new_name.to_string();
        child.parent = new_parent;
        self.inodes.insert(inode, child);
        let new_parent_inode = self.get_inode_mut(new_parent).ok_or(VfsError::NotFound)?;
        new_parent_inode.children.insert(new_name.to_string(), inode);
        Ok(())
    }

    fn stat(&self, inode: u64) -> Result<FileStat, VfsError> {
        let node = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        Ok(FileStat {
            inode: node.inode,
            file_type: node.file_type,
            size: node.data.len() as u64,
            mode: node.mode,
            uid: node.uid,
            gid: node.gid,
            atime: node.atime,
            mtime: node.mtime,
            ctime: node.ctime,
            blocks: (node.data.len() as u64 + 511) / 512,
            blksize: 512,
        })
    }

    fn read(&self, inode: u64, offset: u64, buf: &mut [u8]) -> Result<usize, VfsError> {
        let node = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        if node.file_type != FileType::Regular && node.file_type != FileType::Symlink {
            return Err(VfsError::InvalidPath);
        }
        let data = &node.data;
        if offset >= data.len() as u64 {
            return Ok(0);
        }
        let end = core::cmp::min(data.len(), offset as usize + buf.len());
        let n = end - offset as usize;
        buf[..n].copy_from_slice(&data[offset as usize..end]);
        Ok(n)
    }

    fn write(&mut self, inode: u64, offset: u64, buf: &[u8]) -> Result<usize, VfsError> {
        let node = self.get_inode_mut(inode).ok_or(VfsError::NotFound)?;
        if node.file_type != FileType::Regular {
            return Err(VfsError::InvalidPath);
        }
        let required = offset as usize + buf.len();
        if node.data.len() < required {
            node.data.resize(required, 0);
        }
        node.data[offset as usize..offset as usize + buf.len()].copy_from_slice(buf);
        node.mtime = 0;
        Ok(buf.len())
    }

    fn truncate(&mut self, inode: u64, size: u64) -> Result<(), VfsError> {
        let node = self.get_inode_mut(inode).ok_or(VfsError::NotFound)?;
        if node.file_type != FileType::Regular {
            return Err(VfsError::InvalidPath);
        }
        node.data.truncate(size as usize);
        node.mtime = 0;
        Ok(())
    }

    fn readdir(&self, inode: u64, _offset: u64, entries: &mut Vec<DirEntry>) -> Result<usize, VfsError> {
        let node = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        if node.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        for (name, &child_inode) in &node.children {
            if let Some(child) = self.get_inode(child_inode) {
                entries.push(DirEntry::new(child_inode, name.clone(), child.file_type));
            }
        }
        Ok(entries.len())
    }

    fn mkdir(&mut self, parent: u64, name: &str, mode: u32) -> Result<u64, VfsError> {
        let parent_inode = self.get_inode(parent).ok_or(VfsError::NotFound)?;
        if parent_inode.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        if parent_inode.children.contains_key(name) {
            return Err(VfsError::AlreadyExists);
        }
        let inode = self.allocate_inode(parent, name, FileType::Directory, mode);
        Ok(inode)
    }

    fn rmdir(&mut self, parent: u64, name: &str) -> Result<(), VfsError> {
        let parent_inode = self.get_inode_mut(parent).ok_or(VfsError::NotFound)?;
        if parent_inode.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        let inode = parent_inode.children.remove(name).ok_or(VfsError::NotFound)?;
        let child = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        if child.file_type != FileType::Directory {
            return Err(VfsError::NotADirectory);
        }
        if child.children.len() > 2 {
            return Err(VfsError::NotEmpty);
        }
        self.inodes.remove(&inode);
        Ok(())
    }

    fn symlink(&mut self, parent: u64, name: &str, target: &str) -> Result<u64, VfsError> {
        let inode = self.allocate_inode(parent, name, FileType::Symlink, 0o777);
        let node = self.get_inode_mut(inode).unwrap();
        node.data = target.as_bytes().to_vec();
        Ok(inode)
    }

    fn readlink(&self, inode: u64) -> Result<String, VfsError> {
        let node = self.get_inode(inode).ok_or(VfsError::NotFound)?;
        if node.file_type != FileType::Symlink {
            return Err(VfsError::InvalidPath);
        }
        String::from_utf8(node.data.clone()).map_err(|_| VfsError::InvalidPath)
    }

    fn sync(&mut self) -> Result<(), VfsError> {
        Ok(())
    }
}

impl Default for RamFs {
    fn default() -> Self {
        Self::new()
    }
}

pub fn init_vfs() -> Vfs {
    let mut vfs = Vfs::new();
    let ramfs = Box::new(RamFs::new());
    vfs.mount("/", ramfs, None, "").unwrap();
    vfs
}