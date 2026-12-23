//! ATA PIO and FAT16 for the single, primary IDE disk in QEMU's pc machine.
use crate::{input, millis, out};
use core::arch::asm;

const DATA: u16 = 0x1f0;
const STATUS: u16 = 0x1f7;
const SECTOR: usize = 512;
const BSY: u8 = 0x80;
const DRQ: u8 = 0x08;
const ERR_DF: u8 = 0x21;

fn status() -> u8 {
    // SAFETY: this driver owns the primary IDE ports in the supported VM.
    unsafe { input(STATUS) }
}

fn wait(need_data: bool, check_error: bool) -> Option<()> {
    let deadline = millis() + 250;
    loop {
        let flags = status();
        if flags == 0xff || flags == 0 || millis() >= deadline {
            return None;
        }
        if flags & BSY == 0 {
            if check_error && flags & ERR_DF != 0 {
                return None;
            }
            if (flags & DRQ != 0) == need_data {
                return Some(());
            }
        }
        core::hint::spin_loop();
    }
}

fn begin(lba: u32, cmd: u8) -> Option<()> {
    if lba >= 1 << 28 {
        return None;
    }
    // SAFETY: ports are for primary master, interrupts disabled and one driver active.
    unsafe {
        out(0x3f6, 2);
        out(0x1f6, 0xe0 | (lba >> 24) as u8);
        for _ in 0..4 {
            input(0x3f6);
        }
        wait(false, false)?;
        out(0x1f2, 1);
        out(0x1f3, lba as u8);
        out(0x1f4, (lba >> 8) as u8);
        out(0x1f5, (lba >> 16) as u8);
        out(STATUS, cmd);
        for _ in 0..4 {
            input(0x3f6);
        }
    }
    wait(true, true)
}

fn read(lba: u32) -> Option<[u8; SECTOR]> {
    begin(lba, 0x20)?;
    let mut buffer = [0; SECTOR];
    for bytes in buffer.as_chunks_mut::<2>().0 {
        let word: u16;
        // SAFETY: DRQ is set for a single-sector, 256-word PIO transfer.
        unsafe { asm!("in ax, dx", in("dx") DATA, out("ax") word, options(nomem, nostack)) };
        bytes.copy_from_slice(&word.to_le_bytes());
    }
    wait(false, true)?;
    Some(buffer)
}

fn write(lba: u32, buffer: &[u8; SECTOR]) -> Option<()> {
    begin(lba, 0x30)?;
    for bytes in buffer.as_chunks::<2>().0 {
        let word = u16::from_le_bytes([bytes[0], bytes[1]]);
        // SAFETY: DRQ is set for a single-sector, 256-word PIO transfer.
        unsafe { asm!("out dx, ax", in("dx") DATA, in("ax") word, options(nomem, nostack)) };
    }
    wait(false, true)?;
    // SAFETY: the previous transfer has completed, so the device accepts FLUSH CACHE.
    unsafe { out(STATUS, 0xe7) };
    wait(false, true)
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn dword(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

#[derive(Clone, Copy)]
pub struct Entry {
    pub name: [u8; 11],
    pub cluster: u16,
    pub size: u32,
    pub directory: bool,
}

impl Entry {
    pub const EMPTY: Self = Self {
        name: [b' '; 11],
        cluster: 0,
        size: 0,
        directory: false,
    };

    pub fn label(&self, buffer: &mut [u8; 12]) -> usize {
        let mut len = 0;
        for (i, &byte) in self.name.iter().enumerate() {
            if byte == b' ' {
                continue;
            }
            if i == 8 {
                buffer[len] = b'.';
                len += 1;
            }
            buffer[len] = if byte.is_ascii_graphic() { byte } else { b'?' };
            len += 1;
        }
        len
    }
}

pub struct Fat16 {
    fat: u32,
    root: u32,
    root_entries: usize,
    data: u32,
    cluster_sectors: u32,
    max_cluster: u32,
}

impl Fat16 {
    pub fn mount() -> Option<Self> {
        let mbr = read(0)?;
        if mbr[510..] != [0x55, 0xaa] || mbr[450] != 0xef {
            return None;
        }
        let base = dword(&mbr, 454);
        let partition_size = dword(&mbr, 458);
        if base == 0 || base.checked_add(partition_size)? > 1 << 28 {
            return None;
        }
        let bpb = read(base)?;
        let cluster_sectors = u32::from(bpb[13]);
        let reserved = u32::from(word(&bpb, 14));
        let copies = u32::from(bpb[16]);
        let root_entries = usize::from(word(&bpb, 17));
        let fat_size = u32::from(word(&bpb, 22));
        let total16 = u32::from(word(&bpb, 19));
        let total = if total16 == 0 {
            dword(&bpb, 32)
        } else {
            total16
        };
        if bpb[510..] != [0x55, 0xaa]
            || word(&bpb, 11) != 512
            || !cluster_sectors.is_power_of_two()
            || cluster_sectors > 128
            || reserved == 0
            || copies == 0
            || fat_size == 0
            || root_entries == 0
            || total > partition_size
        {
            return None;
        }
        let root_relative = reserved + copies * fat_size;
        let data_relative = root_relative + root_entries.div_ceil(16) as u32;
        let clusters = total.checked_sub(data_relative)? / cluster_sectors;
        if !(4085..65525).contains(&clusters) || clusters + 2 > fat_size * 256 {
            return None;
        }
        Some(Self {
            fat: base + reserved,
            root: base + root_relative,
            root_entries,
            data: base + data_relative,
            cluster_sectors,
            max_cluster: (clusters + 1).min(0xffef),
        })
    }

    fn cluster_start(&self, cluster: u16) -> Option<u32> {
        let cluster = u32::from(cluster);
        (2..=self.max_cluster)
            .contains(&cluster)
            .then(|| self.data + (cluster - 2) * self.cluster_sectors)
    }

    fn next(&self, cluster: u16) -> Option<Option<u16>> {
        self.cluster_start(cluster)?;
        let index = u32::from(cluster) * 2;
        let sector = read(self.fat + index / SECTOR as u32)?;
        let next = word(&sector, index as usize % SECTOR);
        if next >= 0xfff8 {
            Some(None)
        } else {
            self.cluster_start(next).map(|_| Some(next))
        }
    }

    /// Visit FAT short-name entries, stopping when the callback returns false.
    pub fn list(&self, mut directory: u16, mut visit: impl FnMut(Entry) -> bool) -> Option<()> {
        // Cap chain traversal on malformed or cyclic volumes.
        for _ in 0..self.max_cluster {
            let (start, count) = if directory == 0 {
                (self.root, self.root_entries)
            } else {
                (
                    self.cluster_start(directory)?,
                    self.cluster_sectors as usize * 16,
                )
            };
            for i in 0..count.div_ceil(16) {
                let sector = read(start + i as u32)?;
                for item in sector
                    .as_chunks::<32>()
                    .0
                    .iter()
                    .take(count.saturating_sub(i * 16))
                {
                    if item[0] == 0 {
                        return Some(());
                    }
                    if item[0] == 0xe5 || item[0] == b'.' || item[11] & 8 != 0 {
                        continue;
                    }
                    let entry = Entry {
                        name: item[..11].try_into().unwrap(),
                        cluster: word(item, 26),
                        size: dword(item, 28),
                        directory: item[11] & 16 != 0,
                    };
                    if !visit(entry) {
                        return Some(());
                    }
                }
            }
            if directory == 0 {
                return Some(());
            }
            match self.next(directory)? {
                Some(cluster) => directory = cluster,
                None => return Some(()),
            }
        }
        None
    }

    pub fn find(&self, directory: u16, name: &[u8; 11]) -> Option<Entry> {
        let mut found = None;
        self.list(directory, |entry| {
            if &entry.name != name {
                return true;
            }
            found = Some(entry);
            false
        })?;
        found
    }

    /// Read up to the number of bytes that fit in `buffer`.
    pub fn read_file(&self, entry: Entry, buffer: &mut [u8]) -> Option<usize> {
        if entry.directory {
            return None;
        }
        let len = buffer.len().min(entry.size as usize);
        let mut cluster = entry.cluster;
        let mut chunks = buffer[..len].chunks_mut(SECTOR).peekable();
        while chunks.peek().is_some() {
            let start = self.cluster_start(cluster)?;
            for sector in 0..self.cluster_sectors {
                let Some(chunk) = chunks.next() else {
                    return Some(len);
                };
                chunk.copy_from_slice(&read(start + sector)?[..chunk.len()]);
            }
            if chunks.peek().is_some() {
                cluster = self.next(cluster)??;
            }
        }
        Some(len)
    }

    fn settings_file(&self) -> Option<Entry> {
        let system = self.find(0, b"SYSTEM     ")?;
        if !system.directory {
            return None;
        }
        let entry = self.find(system.cluster, b"SETTINGSBIN")?;
        (!entry.directory && entry.size == SECTOR as u32).then_some(entry)
    }

    pub fn load_settings(&self) -> Option<[u8; SECTOR]> {
        let mut bytes = [0; SECTOR];
        self.read_file(self.settings_file()?, &mut bytes)?;
        Some(bytes)
    }

    pub fn save_settings(&self, bytes: &[u8; SECTOR]) -> Option<()> {
        let lba = self.cluster_start(self.settings_file()?.cluster)?;
        write(lba, bytes)?;
        (read(lba)? == *bytes).then_some(())
    }
}
