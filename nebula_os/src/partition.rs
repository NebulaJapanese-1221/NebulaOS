use alloc::vec::Vec;

const MBR_SIGNATURE: [u8; 2] = [0x55, 0xAA];
const PARTITION_TABLE_OFFSET: usize = 446;
const PARTITION_ENTRY_SIZE: usize = 16;
const PARTITION_COUNT: usize = 4;
const GPT_PROTECTIVE_TYPE: u8 = 0xEE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Partition {
    pub index: u8,
    pub partition_type: u8,
    pub first_lba: u32,
    pub sector_count: u32,
    pub bootable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MbrError {
    InvalidSectorSize,
    InvalidSignature,
    InvalidBootIndicator { entry: u8, value: u8 },
    InvalidStartLba { entry: u8 },
    SectorRangeOverflow { entry: u8 },
}

pub fn parse_mbr(sector: &[u8]) -> Result<Vec<Partition>, MbrError> {
    if sector.len() != 512 {
        return Err(MbrError::InvalidSectorSize);
    }
    if sector[510..512] != MBR_SIGNATURE {
        return Err(MbrError::InvalidSignature);
    }

    let mut partitions = Vec::new();
    for index in 0..PARTITION_COUNT {
        let start = PARTITION_TABLE_OFFSET + index * PARTITION_ENTRY_SIZE;
        let entry = &sector[start..start + PARTITION_ENTRY_SIZE];
        let boot_indicator = entry[0];
        let partition_type = entry[4];
        let first_lba = u32::from_le_bytes(entry[8..12].try_into().unwrap());
        let sector_count = u32::from_le_bytes(entry[12..16].try_into().unwrap());

        if partition_type == 0 && first_lba == 0 && sector_count == 0 {
            continue;
        }
        if boot_indicator != 0 && boot_indicator != 0x80 {
            return Err(MbrError::InvalidBootIndicator {
                entry: index as u8,
                value: boot_indicator,
            });
        }
        if partition_type == 0 || first_lba == 0 || sector_count == 0 {
            return Err(MbrError::InvalidStartLba {
                entry: index as u8,
            });
        }
        if u64::from(first_lba) + u64::from(sector_count) > u64::from(u32::MAX) + 1 {
            return Err(MbrError::SectorRangeOverflow {
                entry: index as u8,
            });
        }

        partitions.push(Partition {
            index: index as u8,
            partition_type,
            first_lba,
            sector_count,
            bootable: boot_indicator == 0x80,
        });
    }

    Ok(partitions)
}

pub fn is_gpt_protective_mbr(partitions: &[Partition]) -> bool {
    partitions
        .iter()
        .any(|partition| partition.partition_type == GPT_PROTECTIVE_TYPE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_mbr() -> [u8; 512] {
        let mut sector = [0; 512];
        sector[510..512].copy_from_slice(&MBR_SIGNATURE);
        sector
    }

    fn set_partition(
        sector: &mut [u8; 512],
        index: usize,
        boot_indicator: u8,
        partition_type: u8,
        first_lba: u32,
        sector_count: u32,
    ) {
        let start = PARTITION_TABLE_OFFSET + index * PARTITION_ENTRY_SIZE;
        sector[start] = boot_indicator;
        sector[start + 4] = partition_type;
        sector[start + 8..start + 12].copy_from_slice(&first_lba.to_le_bytes());
        sector[start + 12..start + 16].copy_from_slice(&sector_count.to_le_bytes());
    }

    #[test]
    fn parses_primary_partition_entries_and_skips_empty_slots() {
        let mut sector = empty_mbr();
        set_partition(&mut sector, 0, 0x80, 0x83, 2048, 4096);
        set_partition(&mut sector, 2, 0, GPT_PROTECTIVE_TYPE, 1, 8191);

        let partitions = parse_mbr(&sector).unwrap();
        assert_eq!(
            partitions,
            [
                Partition {
                    index: 0,
                    partition_type: 0x83,
                    first_lba: 2048,
                    sector_count: 4096,
                    bootable: true,
                },
                Partition {
                    index: 2,
                    partition_type: GPT_PROTECTIVE_TYPE,
                    first_lba: 1,
                    sector_count: 8191,
                    bootable: false,
                },
            ]
        );
        assert!(is_gpt_protective_mbr(&partitions));
    }

    #[test]
    fn rejects_invalid_signature_entries_and_ranges() {
        let mut sector = [0; 512];
        assert_eq!(parse_mbr(&sector), Err(MbrError::InvalidSignature));
        assert_eq!(
            parse_mbr(&[0; 511]),
            Err(MbrError::InvalidSectorSize)
        );

        sector = empty_mbr();
        set_partition(&mut sector, 0, 1, 0x83, 1, 2);
        assert_eq!(
            parse_mbr(&sector),
            Err(MbrError::InvalidBootIndicator {
                entry: 0,
                value: 1,
            })
        );

        set_partition(&mut sector, 0, 0, 0x83, u32::MAX, 2);
        assert_eq!(
            parse_mbr(&sector),
            Err(MbrError::SectorRangeOverflow { entry: 0 })
        );
    }
}
