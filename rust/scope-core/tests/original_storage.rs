//! Does the same with the files as the original's program did in an emulator, and compares all
//! that goes to the flash. `EmuStorage.java` has the format of the recordings.

use std::{fs, mem};

use scope_core::storage::{BLOCK, BLOCKS, Memory, PAGE, Storage};

/// Flash like the chip's: erasing sets all bits, writing only clears them.
struct Flash {
    bytes: Vec<u8>,
    /// What went to it, as in the recording.
    log: Vec<u8>,
    /// Blocks on which writing has no effect.
    broken: Vec<u8>,
}

impl Flash {
    fn new(bytes: Vec<u8>) -> Self {
        Self { bytes, log: vec![], broken: vec![] }
    }
}

impl Memory for Flash {
    fn read(&mut self, at: usize, bytes: &mut [u8]) {
        bytes.copy_from_slice(&self.bytes[at..][..bytes.len()]);
    }
    fn program(&mut self, at: usize, bytes: &[u8]) {
        assert!(
            at.is_multiple_of(PAGE)
                && bytes.len().is_multiple_of(PAGE)
                && at % BLOCK + bytes.len() <= BLOCK
        );
        let pages = [at / BLOCK, at % BLOCK / PAGE, bytes.len() / PAGE].map(|n| n as u8);
        self.log.push(2);
        self.log.extend(pages);
        self.log.extend(bytes);
        if !self.broken.contains(&pages[0]) {
            for (old, new) in self.bytes[at..].iter_mut().zip(bytes) {
                *old &= new;
            }
        }
    }
    fn erase(&mut self, at: usize) {
        assert!(at.is_multiple_of(BLOCK));
        self.log.extend([1, (at / BLOCK) as u8]);
        self.bytes[at..][..BLOCK].fill(0xff);
    }
}

struct Recording(Vec<u8>, usize);

impl Recording {
    fn open(name: &str) -> Self {
        let path = format!("{}/tests/vectors/{name}", env!("CARGO_MANIFEST_DIR"));
        Self(fs::read(path).unwrap(), 0)
    }
    fn take(&mut self, n: usize) -> &[u8] {
        self.1 += n;
        &self.0[self.1 - n..self.1]
    }
    fn byte(&mut self) -> usize {
        self.take(1)[0].into()
    }
    fn text(&mut self) -> Vec<u8> {
        let n = self.byte();
        self.take(n).to_vec()
    }
    fn image(&mut self) -> Vec<u8> {
        let mut image = vec![0xff; BLOCKS * BLOCK];
        for _ in 0..self.byte() {
            let block = self.byte();
            image[block * BLOCK..][..BLOCK].copy_from_slice(self.take(BLOCK));
        }
        image
    }
    /// What went to the flash.
    fn log(&mut self) -> Vec<u8> {
        let from = self.1;
        loop {
            match self.byte() {
                0 => break,
                1 => self.1 += 1,
                _ => self.1 += self.0[self.1 + 2] as usize * PAGE + 3,
            }
        }
        self.0[from..self.1 - 1].to_vec()
    }
}

/// Readable when it fails: each erase and write without the bytes.
fn short(log: &[u8]) -> Vec<String> {
    let mut log = Recording(log.to_vec(), 0);
    let mut out = vec![];
    while log.1 < log.0.len() {
        if log.byte() == 1 {
            out.push(format!("erase {}", log.byte()));
        } else {
            let (block, page, pages) = (log.byte(), log.byte(), log.byte());
            let sum = log.take(pages * PAGE).iter().fold(0u32, |a, &b| a * 31 % 65521 + b as u32);
            out.push(format!("write {block}.{page}+{pages} {sum:x}"));
        }
    }
    out
}

fn same(scenario: &str) {
    let all = fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/vectors")).unwrap();
    let names = all.map(|file| file.unwrap().file_name().into_string().unwrap());
    let names: Vec<_> =
        names.filter(|name| name.starts_with(&format!("storage_{scenario}"))).collect();
    assert!(!names.is_empty());
    for name in names {
        replay(&name);
    }
}

fn replay(name: &str) {
    let mut recording = Recording::open(name);
    let mut storage = Storage::mount(Flash::new(vec![0xff; BLOCKS * BLOCK]));
    for i in 0.. {
        let kind = recording.byte();
        let what = match kind {
            0 => break,
            1 => {
                storage = Storage::mount(storage.memory);
                "start".into()
            }
            2 => {
                let file = String::from_utf8(recording.text()).unwrap();
                let mut bytes = [0; 180];
                let opened = storage.read(&file, &mut bytes);
                let log = recording.log();
                assert_eq!(recording.byte() == 1, opened, "{name} {i} {file}");
                let expected = recording.text();
                assert_eq!(expected, bytes[..expected.len()], "{name} {i} {file}");
                assert!(bytes[expected.len()..].iter().all(|&b| b == 0));
                assert!(log.is_empty() && storage.memory.log.is_empty());
                continue;
            }
            3 => {
                let file = String::from_utf8(recording.text()).unwrap();
                let bytes = recording.text();
                // Nothing means that the original could not open it.
                let opened = storage.write(&file, if bytes.is_empty() { &[1] } else { &bytes });
                assert_eq!(!bytes.is_empty(), opened, "{name} {i} {file}");
                file
            }
            4 => {
                storage.format();
                "format".into()
            }
            5 => {
                let files = ["factory_0", "factory_1", "factory_2"].map(|file| {
                    let mut bytes = [0; 180];
                    storage.read(file, &mut bytes).then_some((file, bytes))
                });
                storage.format();
                for (file, bytes) in files.into_iter().flatten() {
                    storage.write(file, &bytes);
                }
                "factory reset".into()
            }
            6 => {
                storage = Storage::mount(Flash::new(recording.image()));
                "start with an image".into()
            }
            _ => {
                storage.memory.broken = recording.text();
                continue;
            }
        };
        let (original, ours) = (recording.log(), mem::take(&mut storage.memory.log));
        assert_eq!(short(&original), short(&ours), "{name} {i} {what}");
        assert!(original == ours, "{name} {i} {what}");
    }
    assert!(recording.image() == storage.memory.bytes, "{name}");
    assert_eq!(recording.1, recording.0.len());
}

#[test]
fn first_start_and_many_writes() {
    same("life");
}

#[test]
fn factory_reset() {
    same("reset");
}

#[test]
fn worn_blocks_move() {
    same("move");
}

#[test]
fn damaged_blocks() {
    same("damaged");
}

#[test]
fn half_written_pages() {
    same("half");
}

#[test]
fn other_versions() {
    same("old");
}

#[test]
fn blocks_that_cannot_be_written() {
    same("broken");
}

#[test]
fn power_cuts() {
    same("cut");
}

/// Goes on from an image that the Rust version made in 40 000 writes, after the original read it.
#[test]
fn image_of_the_rust_version() {
    same("rust");
}
