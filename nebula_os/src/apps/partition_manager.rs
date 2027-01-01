use crate::partition::{self, Partition};
use crate::vga::{Color, ColorCode, ScreenChar};
use crate::window_manager::wm::Window;
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

struct DiskInfo {
    label: String,
    model: String,
    capacity: String,
    partitions: Vec<Partition>,
    status: String,
}

pub struct PartitionManagerState {
    disks: Vec<DiskInfo>,
}

impl PartitionManagerState {
    pub fn new() -> Self {
        Self { disks: Vec::new() }
    }

    pub fn create_window(&mut self) -> Window {
        let mut window = Window::new("Partition Manager".to_owned(), 3, 2, 72, 21);
        self.refresh(&mut window);
        window
    }

    pub fn refresh(&mut self, window: &mut Window) {
        self.scan_disks();
        clear(window);
        write_line(window, 2, 0, "DISK PARTITIONS", Color::LightCyan);
        write_line(
            window,
            2,
            1,
            "Read-only MBR view | press R to rescan",
            Color::Yellow,
        );

        if self.disks.is_empty() {
            write_line(
                window,
                2,
                4,
                "No supported disks detected.",
                Color::LightGray,
            );
        }

        let mut row = 3;
        for disk in &self.disks {
            if row + 2 >= window.contents.len() {
                break;
            }
            write_line(
                window,
                2,
                row,
                &format!("{} {} ({})", disk.label, disk.model, disk.capacity),
                Color::White,
            );
            row += 1;
            if !disk.status.is_empty() {
                write_line(window, 4, row, &disk.status, Color::Yellow);
                row += 1;
                continue;
            }
            if disk.partitions.is_empty() {
                write_line(
                    window,
                    4,
                    row,
                    "No primary partitions found.",
                    Color::LightGray,
                );
                row += 1;
                continue;
            }
            for entry in &disk.partitions {
                if row >= window.contents.len() - 1 {
                    break;
                }
                write_line(
                    window,
                    4,
                    row,
                    &format!(
                        "{}  type {:02X}  start {}  sectors {}{}",
                        entry.index + 1,
                        entry.partition_type,
                        entry.first_lba,
                        entry.sector_count,
                        if entry.bootable { "  bootable" } else { "" }
                    ),
                    Color::LightGray,
                );
                row += 1;
            }
        }

        window.needs_redraw = true;
    }

    pub fn handle_key(&mut self, window: &mut Window, key: u8) {
        if key == b'r' || key == b'R' {
            self.refresh(window);
        }
    }

    fn scan_disks(&mut self) {
        self.disks.clear();
        for (bus, drive, model, _, size, unit) in crate::ata::list() {
            let mut sector = [0; 512];
            crate::ata::read(bus, drive, 0, &mut sector);
            let (partitions, status) = match partition::parse_mbr(&sector) {
                Ok(partitions) if partition::is_gpt_protective_mbr(&partitions) => (
                    partitions,
                    String::from("GPT layout detected; GPT details are not parsed yet."),
                ),
                Ok(partitions) => (partitions, String::new()),
                Err(_) => (Vec::new(), String::from("Invalid or unsupported MBR.")),
            };
            self.disks.push(DiskInfo {
                label: format!("ATA {}:{}", bus, drive),
                model,
                capacity: format!("{} {}", size, unit),
                partitions,
                status,
            });
        }

        for disk in crate::xhci::mass_storage_devices() {
            let mut sector = [0; 512];
            let (partitions, status) =
                match crate::xhci::read_mass_storage_sector(disk.slot_id, 0, &mut sector) {
                    Ok(()) => match partition::parse_mbr(&sector) {
                        Ok(partitions) if partition::is_gpt_protective_mbr(&partitions) => (
                            partitions,
                            String::from("GPT layout detected; GPT details are not parsed yet."),
                        ),
                        Ok(partitions) => (partitions, String::new()),
                        Err(_) => (Vec::new(), String::from("Invalid or unsupported MBR.")),
                    },
                    Err(error) => (Vec::new(), format!("USB disk read failed: {}", error)),
                };
            self.disks.push(DiskInfo {
                label: format!("USB slot {}", disk.slot_id),
                model: String::from("Mass Storage"),
                capacity: format!("{} x {} bytes", disk.block_count, disk.block_size),
                partitions,
                status,
            });
        }
    }
}

fn clear(window: &mut Window) {
    for row in &mut window.contents {
        row.fill(ScreenChar::new(
            b' ',
            ColorCode::new(Color::White, Color::Black),
        ));
    }
}

fn write_line(window: &mut Window, column: usize, row: usize, text: &str, color: Color) {
    if let Some(line) = window.contents.get_mut(row) {
        for (offset, character) in text
            .bytes()
            .take(window.width.saturating_sub(column))
            .enumerate()
        {
            line[column + offset] = ScreenChar::new(character, ColorCode::new(color, Color::Black));
        }
    }
}
