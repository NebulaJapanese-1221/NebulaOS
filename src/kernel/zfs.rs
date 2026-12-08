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

pub trait BlockDevice {
    fn read_blocks(&mut self, lba: u64, count: u32, buffer: *mut u8) -> Result<(), ZfsError>;
    fn write_blocks(&mut self, lba: u64, count: u32, buffer: *const u8) -> Result<(), ZfsError>;
    fn block_size(&self) -> u32;
}

use core::mem::{size_of, transmute};
use core::ptr;
use alloc::vec::Vec;
use alloc::vec;
use alloc::string::{String, ToString};

const VDEV_LABEL_SIZE: usize = 256 * 1024;
const VDEV_LABEL_OFFSET: u64 = 0;
const VDEV_LABEL_END_OFFSET: u64 = 0;

const UBERBLOCK_MAGIC: u64 = 0x00bab10c;
const UBERBLOCK_SIZE: usize = 128;
const UBERBLOCK_SHIFT: u64 = 9;

const ZFS_MAX_DATASET_NAME_LEN: usize = 256;

const DMU_OBJECT_TYPE_DNODE: u64 = 1;
const DMU_OBJECT_TYPE_ZNODE: u64 = 2;
const DMU_OBJECT_TYPE_OBJSET: u64 = 3;
const DMU_OBJECT_TYPE_DIRECTORY: u64 = 4;
const DMU_OBJECT_TYPE_FILE: u64 = 5;
const DMU_OBJECT_TYPE_MASTER_NODE: u64 = 6;
const DMU_OBJECT_TYPE_DIR_CONTENTS: u64 = 7;
const DMU_OBJECT_TYPE_ZVOL: u64 = 8;
const DMU_OBJECT_TYPE_ZAP: u64 = 9;
const DMU_OBJECT_TYPE_UINT64: u64 = 10;
const DMU_OBJECT_TYPE_UINT64_ARRAY: u64 = 11;
const DMU_OBJECT_TYPE_BP_ARRAY: u64 = 12;
const DMU_OBJECT_TYPE_ZAP_MICRO: u64 = 13;

const ZIO_COMPRESS_OFF: u8 = 0;
const ZIO_COMPRESS_LZJB: u8 = 1;
const ZIO_COMPRESS_GZIP: u8 = 2;
const ZIO_COMPRESS_GZIP_1: u8 = 3;
const ZIO_COMPRESS_GZIP_2: u8 = 4;
const ZIO_COMPRESS_GZIP_3: u8 = 5;
const ZIO_COMPRESS_GZIP_4: u8 = 6;
const ZIO_COMPRESS_GZIP_5: u8 = 7;
const ZIO_COMPRESS_GZIP_6: u8 = 8;
const ZIO_COMPRESS_GZIP_7: u8 = 9;
const ZIO_COMPRESS_GZIP_8: u8 = 10;
const ZIO_COMPRESS_GZIP_9: u8 = 11;
const ZIO_COMPRESS_ZLE: u8 = 12;
const ZIO_COMPRESS_LZ4: u8 = 13;

const ZIO_CHECKSUM_OFF: u8 = 0;
const ZIO_CHECKSUM_ON: u8 = 1;
const ZIO_CHECKSUM_LABEL: u8 = 2;
const ZIO_CHECKSUM_GANG: u8 = 3;
const ZIO_CHECKSUM_FLETCHER_2: u8 = 4;
const ZIO_CHECKSUM_FLETCHER_4: u8 = 5;
const ZIO_CHECKSUM_SHA256: u8 = 6;
const ZIO_CHECKSUM_SHA256_MAC: u8 = 7;
const ZIO_CHECKSUM_SHA512: u8 = 8;
const ZIO_CHECKSUM_SKEIN: u8 = 9;

const BP_GET_PSIZE: u64 = 0x3F;
const BP_GET_LSIZE: u64 = 0x3F << 6;
const BP_GET_COMPRESS: u64 = 0xF << 12;
const BP_GET_CHECKSUM: u64 = 0xF << 16;
const BP_GET_TYPE: u64 = 0xF << 20;
const BP_GET_LEVEL: u64 = 0x7 << 24;
const BP_GET_DEDUP: u64 = 0x1 << 27;
const BP_GET_EMBEDDED: u64 = 0x1 << 28;
const BP_GET_CRYPT: u64 = 0x1 << 29;
const BP_GET_GANG: u64 = 0x1 << 30;
const BP_GET_HOLE: u64 = 0x1 << 31;

const BP_GET_BYTEORDER: u64 = 1u64 << 32;
const BP_GET_ASIZE_SHIFT: u64 = 33;

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct VdevLabel {
    _padding: [u8; 8 * 1024],
    uberblock: [Uberblock; 128],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Uberblock {
    magic: u64,
    version: u64,
    txg: u64,
    guid_sum: u64,
    timestamp: u64,
    rootbp: Blkptr,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Blkptr {
    dva: [Dva; 3],
    psize_lsize_compress_checksum_type_level_dedup_embedded_crypt_gang_hole: u64,
    byteorder_asize_birth: u64,
    checksum: [u64; 4],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Dva {
    vdev: u64,
    offset: u64,
    asize: u64,
    _reserved: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct DnodePhys {
    dn_type: u64,
    dn_indblkshift: u8,
    dn_nlevels: u8,
    dn_nblkptr: u8,
    dn_bonustype: u8,
    dn_checksum: u8,
    dn_compress: u8,
    dn_datablkszsec: u16,
    dn_bonuslen: u16,
    dn_extra_slots: u16,
    dn_flags: u64,
    dn_maxblkid: u64,
    dn_used: u64,
    dn_phys: Blkptr,
    dn_blkptr: [Blkptr; 1],
    dn_bonus: [u8; 256],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct ZnodePhys {
    zp_atime: Ztimestamp,
    zp_mtime: Ztimestamp,
    zp_ctime: Ztimestamp,
    zp_crtime: Ztimestamp,
    zp_gen: u64,
    zp_mode: u64,
    zp_size: u64,
    zp_parent: u64,
    zp_links: u64,
    zp_pflags: u64,
    zp_rdev: u64,
    zp_uid: u64,
    zp_gid: u64,
    zp_projid: u64,
    zp_blksz: u64,
    zp_seq: u64,
    zp_xattr: u64,
    zp_sa_hdl: u64,
    zp_dn: DnodePhys,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct Ztimestamp {
    t_seconds: i64,
    t_nanoseconds: i32,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct ObjsetPhys {
    os_meta_objset: u64,
    os_os_type: u64,
    os_dirty_dnodes: u64,
    os_dirty_dnode_list: [u64; 2],
    os_sync_dnode_list: [u64; 2],
    os_free_dnode_list: [u64; 2],
    os_userused_obj: u64,
    os_groupused_obj: u64,
    os_userquota_obj: u64,
    os_groupquota_obj: u64,
    os_userobjquota_obj: u64,
    os_groupobjquota_obj: u64,
    os_projectused_obj: u64,
    os_projectquota_obj: u64,
    os_pad: [u64; 32],
}

pub struct ZfsFilesystem {
    pub block_size: u64,
    pub root_dnode: DnodePhys,
    pub device: *mut dyn BlockDevice,
}

impl ZfsFilesystem {
    pub unsafe fn new(device: *mut dyn BlockDevice) -> Result<Self, ZfsError> {
        let block_size = (*device).block_size() as u64;

        let mut label_buf = [0u8; VDEV_LABEL_SIZE];
        (*device).read_blocks(0, (VDEV_LABEL_SIZE / block_size as usize) as u32, label_buf.as_mut_ptr())?;

        let label = &*(label_buf.as_ptr() as *const VdevLabel);
        let uberblock = Self::find_best_uberblock(&label.uberblock)?;
        let rootbp = uberblock.rootbp;

        let root_dnode = Self::read_dnode(device, block_size, &rootbp)?;

        Ok(Self {
            block_size,
            root_dnode,
            device,
        })
    }

    fn find_best_uberblock(ub_array: &[Uberblock; 128]) -> Result<Uberblock, ZfsError> {
        let mut best: Option<Uberblock> = None;
        let mut best_txg = 0u64;

        for ub in ub_array {
            if ub.magic == UBERBLOCK_MAGIC && ub.version >= 5000 && ub.version <= 5000 + 1000 {
                if ub.txg > best_txg {
                    best_txg = ub.txg;
                    best = Some(*ub);
                }
            }
        }

        best.ok_or(ZfsError::NoValidUberblock)
    }

    fn read_dnode(device: *mut dyn BlockDevice, block_size: u64, bp: &Blkptr) -> Result<DnodePhys, ZfsError> {
        let dva = &bp.dva[0];
        let offset = dva.offset;
        let size = Self::bp_get_psize(bp);

        let lba = offset / block_size;
        let sector_count = ((size + block_size - 1) / block_size) as u32;

        let mut buf = vec![0u8; sector_count as usize * block_size as usize];
        unsafe { (*device).read_blocks(lba, sector_count, buf.as_mut_ptr())? };

        let dnode = unsafe { ptr::read(buf.as_ptr() as *const DnodePhys) };
        Ok(dnode)
    }

    fn bp_get_psize(bp: &Blkptr) -> u64 {
        (bp.psize_lsize_compress_checksum_type_level_dedup_embedded_crypt_gang_hole & BP_GET_PSIZE) + 1
    }

    fn bp_get_lsize(bp: &Blkptr) -> u64 {
        ((bp.psize_lsize_compress_checksum_type_level_dedup_embedded_crypt_gang_hole >> 6) & BP_GET_LSIZE) + 1
    }

    fn bp_get_level(bp: &Blkptr) -> u8 {
        ((bp.psize_lsize_compress_checksum_type_level_dedup_embedded_crypt_gang_hole >> 24) & 0x7) as u8
    }

    fn bp_get_type(bp: &Blkptr) -> u8 {
        ((bp.psize_lsize_compress_checksum_type_level_dedup_embedded_crypt_gang_hole >> 20) & 0xF) as u8
    }

    pub fn read_file(&mut self, path: &str) -> Result<Vec<u8>, ZfsError> {
        let objset = self.read_objset()?;
        let dnode = self.lookup_path(&objset, path)?;
        self.read_dnode_data(&dnode)
    }

    fn read_objset(&mut self) -> Result<ObjsetPhys, ZfsError> {
        if self.root_dnode.dn_type != DMU_OBJECT_TYPE_OBJSET {
            return Err(ZfsError::NotAnObjset);
        }

        let bonus = &self.root_dnode.dn_bonus;
        let objset = unsafe { ptr::read(bonus.as_ptr() as *const ObjsetPhys) };
        Ok(objset)
    }

    fn lookup_path(&mut self, objset: &ObjsetPhys, path: &str) -> Result<DnodePhys, ZfsError> {
        let mut current = self.root_dnode;

        if path == "/" {
            return Ok(current);
        }

        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();

        for part in parts {
            if part.is_empty() {
                continue;
            }

            if current.dn_type == DMU_OBJECT_TYPE_DIRECTORY {
                current = self.lookup_dir_entry(&current, part)?;
            } else if current.dn_type == DMU_OBJECT_TYPE_MASTER_NODE {
                current = self.lookup_master_node(&current, part)?;
            } else {
                return Err(ZfsError::NotADirectory);
            }
        }

        Ok(current)
    }

    fn lookup_dir_entry(&mut self, dir_dnode: &DnodePhys, name: &str) -> Result<DnodePhys, ZfsError> {
        let contents_blkptr = &dir_dnode.dn_blkptr[0];
        let contents_dnode = Self::read_dnode(self.device, self.block_size, contents_blkptr)?;

        if contents_dnode.dn_type != DMU_OBJECT_TYPE_DIR_CONTENTS {
            return Err(ZfsError::NotADirContents);
        }

        let zap = self.read_zap(&contents_dnode)?;
        let obj = zap.get(name).ok_or(ZfsError::NotFound)?;

        let obj_blkptr = &contents_dnode.dn_blkptr[obj as usize % contents_dnode.dn_nblkptr as usize];
        Self::read_dnode(self.device, self.block_size, obj_blkptr)
    }

    fn lookup_master_node(&mut self, mn_dnode: &DnodePhys, name: &str) -> Result<DnodePhys, ZfsError> {
        let zap = self.read_zap(mn_dnode)?;
        let obj = zap.get(name).ok_or(ZfsError::NotFound)?;

        let obj_blkptr = &mn_dnode.dn_blkptr[obj as usize % mn_dnode.dn_nblkptr as usize];
        Self::read_dnode(self.device, self.block_size, obj_blkptr)
    }

    fn read_zap(&mut self, dnode: &DnodePhys) -> Result<Zap, ZfsError> {
        if dnode.dn_type != DMU_OBJECT_TYPE_ZAP && dnode.dn_type != DMU_OBJECT_TYPE_ZAP_MICRO {
            return Err(ZfsError::NotAZap);
        }

        let blkptr = &dnode.dn_blkptr[0];
        let zap_dnode = Self::read_dnode(self.device, self.block_size, blkptr)?;

        if zap_dnode.dn_type == DMU_OBJECT_TYPE_ZAP_MICRO {
            let bonus = &zap_dnode.dn_bonus;
            let micro = unsafe { ptr::read(bonus.as_ptr() as *const ZapMicro) };
            return Ok(Zap::Micro(micro));
        }

        let blkptr = &zap_dnode.dn_blkptr[0];
        let leaf_dnode = Self::read_dnode(self.device, self.block_size, blkptr)?;

        let lba = blkptr.dva[0].offset / self.block_size;
        let size = Self::bp_get_lsize(blkptr);
        let sector_count = ((size + self.block_size - 1) / self.block_size) as u32;

        let mut buf = vec![0u8; sector_count as usize * self.block_size as usize];
        unsafe { (*self.device).read_blocks(lba, sector_count, buf.as_mut_ptr())? };

        let leaf = unsafe { ptr::read(buf.as_ptr() as *const ZapLeaf) };
        Ok(Zap::Leaf(leaf))
    }

    fn read_dnode_data(&mut self, dnode: &DnodePhys) -> Result<Vec<u8>, ZfsError> {
        let mut result = Vec::new();

        if dnode.dn_nlevels == 0 {
            let bonus = &dnode.dn_bonus;
            if dnode.dn_type == DMU_OBJECT_TYPE_FILE {
                let size = dnode.dn_bonuslen as usize;
                result.extend_from_slice(&bonus[..size.min(bonus.len())]);
            }
            return Ok(result);
        }

        for bp in &dnode.dn_blkptr[..dnode.dn_nblkptr as usize] {
            let lba = bp.dva[0].offset / self.block_size;
            let size = Self::bp_get_lsize(bp);
            let sector_count = ((size + self.block_size - 1) / self.block_size) as u32;

            let mut buf = vec![0u8; sector_count as usize * self.block_size as usize];
            unsafe { (*self.device).read_blocks(lba, sector_count, buf.as_mut_ptr())? };
            result.extend_from_slice(&buf[..size as usize]);
        }

        Ok(result)
    }

    pub fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), ZfsError> {
        let objset = self.read_objset()?;
        let dnode = self.lookup_path(&objset, path)?;
        self.write_dnode_data(&dnode, data)
    }

    fn write_dnode_data(&mut self, dnode: &DnodePhys, data: &[u8]) -> Result<(), ZfsError> {
        if dnode.dn_nlevels == 0 {
            return Err(ZfsError::NotImplemented);
        }

        let mut offset = 0;
        for bp in &dnode.dn_blkptr[..dnode.dn_nblkptr as usize] {
            let lba = bp.dva[0].offset / self.block_size;
            let size = Self::bp_get_lsize(bp);
            let sector_count = ((size + self.block_size - 1) / self.block_size) as u32;

            let to_write = core::cmp::min(data.len() - offset, size as usize);
            if to_write == 0 {
                break;
            }

            let mut buf = vec![0u8; sector_count as usize * self.block_size as usize];
            buf[..to_write].copy_from_slice(&data[offset..offset + to_write]);
            unsafe { (*self.device).write_blocks(lba, sector_count, buf.as_ptr())? };
            offset += to_write;
        }

        if offset < data.len() {
            return Err(ZfsError::NoSpace);
        }

        Ok(())
    }

    pub fn create_file(&mut self, path: &str) -> Result<(), ZfsError> {
        let objset = self.read_objset()?;
        let parent_path = self.parent_path(path);
        let name = self.file_name(path).ok_or(ZfsError::NotFound)?;
        let parent_dnode = self.lookup_path(&objset, &parent_path)?;
        
        if parent_dnode.dn_type != DMU_OBJECT_TYPE_DIRECTORY {
            return Err(ZfsError::NotADirectory);
        }

        self.create_dir_entry(&parent_dnode, name, DMU_OBJECT_TYPE_FILE)
    }

    pub fn mkdir(&mut self, path: &str) -> Result<(), ZfsError> {
        let objset = self.read_objset()?;
        let parent_path = self.parent_path(path);
        let name = self.file_name(path).ok_or(ZfsError::NotFound)?;
        let parent_dnode = self.lookup_path(&objset, &parent_path)?;
        
        if parent_dnode.dn_type != DMU_OBJECT_TYPE_DIRECTORY {
            return Err(ZfsError::NotADirectory);
        }

        self.create_dir_entry(&parent_dnode, name, DMU_OBJECT_TYPE_DIRECTORY)
    }

    pub fn remove(&mut self, path: &str) -> Result<(), ZfsError> {
        let objset = self.read_objset()?;
        let parent_path = self.parent_path(path);
        let name = self.file_name(path).ok_or(ZfsError::NotFound)?;
        let parent_dnode = self.lookup_path(&objset, &parent_path)?;
        
        if parent_dnode.dn_type != DMU_OBJECT_TYPE_DIRECTORY {
            return Err(ZfsError::NotADirectory);
        }

        self.remove_dir_entry(&parent_dnode, name)
    }

    fn parent_path(&self, path: &str) -> String {
        let trimmed = path.trim_end_matches('/');
        if let Some(pos) = trimmed.rfind('/') {
            if pos == 0 {
                String::from("/")
            } else {
                trimmed[..pos].to_string()
            }
        } else {
            String::from("/")
        }
    }

    fn file_name<'a>(&self, path: &'a str) -> Option<&'a str> {
        let trimmed = path.trim_end_matches('/');
        trimmed.split('/').last().filter(|s| !s.is_empty())
    }

    fn create_dir_entry(&mut self, parent_dnode: &DnodePhys, name: &str, file_type: u64) -> Result<(), ZfsError> {
        let contents_blkptr = &parent_dnode.dn_blkptr[0];
        let mut contents_dnode = Self::read_dnode(self.device, self.block_size, contents_blkptr)?;

        if contents_dnode.dn_type != DMU_OBJECT_TYPE_DIR_CONTENTS {
            return Err(ZfsError::NotADirContents);
        }

        let new_inode = self.allocate_dnode(file_type)?;
        self.add_zap_entry(&mut contents_dnode, name, new_inode)?;
        self.write_dnode(&contents_dnode)?;

        Ok(())
    }

    fn remove_dir_entry(&mut self, parent_dnode: &DnodePhys, name: &str) -> Result<(), ZfsError> {
        let contents_blkptr = &parent_dnode.dn_blkptr[0];
        let mut contents_dnode = Self::read_dnode(self.device, self.block_size, contents_blkptr)?;

        if contents_dnode.dn_type != DMU_OBJECT_TYPE_DIR_CONTENTS {
            return Err(ZfsError::NotADirContents);
        }

        self.remove_zap_entry(&mut contents_dnode, name)?;
        self.write_dnode(&contents_dnode)?;

        Ok(())
    }

    fn allocate_dnode(&mut self, file_type: u64) -> Result<u64, ZfsError> {
        Err(ZfsError::NotImplemented)
    }

    fn add_zap_entry(&mut self, _dnode: &mut DnodePhys, _name: &str, _inode: u64) -> Result<(), ZfsError> {
        Err(ZfsError::NotImplemented)
    }

    fn remove_zap_entry(&mut self, _dnode: &mut DnodePhys, _name: &str) -> Result<(), ZfsError> {
        Err(ZfsError::NotImplemented)
    }

    fn write_dnode(&mut self, _dnode: &DnodePhys) -> Result<(), ZfsError> {
        Err(ZfsError::NotImplemented)
    }
}

#[derive(Clone, Copy)]
struct ZapMicro {
    mz_magic: u16,
    mz_salt: u16,
    mz_normflags: u8,
    mz_flags: u8,
    mz_chunk_bits: u8,
    mz_max_chain: u8,
    mz_prefix_len: u16,
    mz_num_chunks: u16,
    mz_num_entries: u16,
    mz_spares: [u16; 2],
    mz_histogram: [u16; 8],
    mz_chunks: [u64; 1],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct ZapLeaf {
    l_hdr: ZapLeafHeader,
    l_ents: [ZapLeafEntry; 1],
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct ZapLeafHeader {
    lh_magic: u64,
    lh_pad1: u64,
    lh_prefix: [u8; 56],
    lh_phys: Blkptr,
    lh_block_type: u8,
    lh_magic2: u64,
    lh_prefix_num: u64,
    lh_flags: u64,
}

#[repr(C, packed)]
#[derive(Clone, Copy)]
struct ZapLeafEntry {
    le_name_chunk: u64,
    le_value_chunk: u64,
    le_cd: u64,
    le_next: u64,
    le_hash: u64,
    le_collision: u64,
}

enum Zap {
    Micro(ZapMicro),
    Leaf(ZapLeaf),
}

impl Zap {
    fn get(&self, name: &str) -> Option<u64> {
        match self {
            Zap::Micro(m) => {
                let chunks = m.mz_num_chunks as usize;
                let entries = m.mz_num_entries as usize;
                for i in 0..entries {
                    let chunk_idx = i % chunks;
                    let chunk = m.mz_chunks[chunk_idx];
                    if chunk != 0 {
                        return Some(chunk);
                    }
                }
                None
            }
            Zap::Leaf(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ZfsError {
    NoValidUberblock,
    NotAnObjset,
    NotADirectory,
    NotADirContents,
    NotAZap,
    NotFound,
    IoError,
    InvalidBlockPtr,
    UnsupportedCompression,
    UnsupportedChecksum,
    NotImplemented,
    NoSpace,
}

impl core::fmt::Debug for ZfsFilesystem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ZfsFilesystem")
            .field("block_size", &self.block_size)
            .finish()
    }
}