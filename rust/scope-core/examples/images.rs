//! For `analysis/ghidra/firmware.py`: makes the flash that holds the given files, or reads them
//! back. A file is the length of its name (1 byte), its length (2 bytes), the name and the bytes.

use std::io::{self, Read, Write};

use scope_core::storage::{BLOCK, BLOCKS, Memory, Storage};

struct Flash(Vec<u8>);

impl Memory for Flash {
    fn read(&mut self, at: usize, bytes: &mut [u8]) {
        bytes.copy_from_slice(&self.0[at..][..bytes.len()]);
    }
    fn program(&mut self, at: usize, bytes: &[u8]) {
        self.0[at..][..bytes.len()].copy_from_slice(bytes);
    }
    fn erase(&mut self, at: usize) {
        self.0[at..][..BLOCK].fill(0xff);
    }
}

fn main() {
    let mut input = vec![];
    io::stdin().read_to_end(&mut input).unwrap();
    let out = if std::env::args().nth(1).unwrap() == "make" { make(&input) } else { read(input) };
    io::stdout().write_all(&out).unwrap();
}

fn make(mut files: &[u8]) -> Vec<u8> {
    let mut storage = Storage::mount(Flash(vec![0xff; BLOCKS * BLOCK]));
    while let [name, a, b, rest @ ..] = files {
        let (name, rest) = rest.split_at((*name).into());
        let (bytes, rest) = rest.split_at(u16::from_le_bytes([*a, *b]).into());
        assert!(storage.write(std::str::from_utf8(name).unwrap(), bytes));
        files = rest;
    }
    storage.memory.0
}

fn read(flash: Vec<u8>) -> Vec<u8> {
    let mut storage = Storage::find(Flash(flash)).expect("no file system");
    let mut names = vec!["settings".to_string()];
    names.extend((0..3).flat_map(|i| [format!("calib_{i}"), format!("factory_{i}")]));
    names.extend((0..8).map(|i| format!("state_{i}")));
    names.sort();
    let mut out = vec![];
    for name in names {
        // The length is where what was there before starts to show.
        let (mut a, mut b) = ([0; 1000], [1; 1000]);
        if storage.read(&name, &mut a) && storage.read(&name, &mut b) {
            let len = a.iter().zip(&b).rposition(|(a, b)| a == b).map_or(0, |last| last + 1);
            out.push(name.len() as u8);
            out.extend((len as u16).to_le_bytes());
            out.extend(name.bytes());
            out.extend(&a[..len]);
        }
    }
    out
}
