//! Takes the power away at many points in the writes to the flash. All files must still be there,
//! the one that is being written with its old or its new contents, or gone if it is being removed.

use std::{collections::BTreeMap, mem};

use scope_core::storage::{BLOCK, BLOCKS, Memory, Storage};

const NAMES: [&str; 15] = [
    "settings",
    "calib_0",
    "calib_1",
    "calib_2",
    "factory_0",
    "factory_1",
    "factory_2",
    "state_0",
    "state_1",
    "state_2",
    "state_3",
    "state_4",
    "state_5",
    "state_6",
    "state_7",
];

struct Flash {
    bytes: Vec<u8>,
    /// Where each change was, and the bytes after it.
    changes: Vec<(usize, Vec<u8>)>,
}

impl Flash {
    fn change(&mut self, at: usize, new: Vec<u8>) {
        self.bytes[at..][..new.len()].copy_from_slice(&new);
        self.changes.push((at, new));
    }
}

impl Memory for Flash {
    fn read(&mut self, at: usize, bytes: &mut [u8]) {
        bytes.copy_from_slice(&self.bytes[at..][..bytes.len()]);
    }
    fn program(&mut self, at: usize, bytes: &[u8]) {
        let new = self.bytes[at..].iter().zip(bytes).map(|(old, new)| old & new).collect();
        self.change(at, new);
    }
    fn erase(&mut self, at: usize) {
        self.change(at, vec![0xff; BLOCK]);
    }
}

fn start(bytes: &[u8]) -> Storage<Flash> {
    Storage::mount(Flash { bytes: bytes.to_vec(), changes: vec![] })
}

fn random(seed: &mut u32) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 5;
    (*seed >> 8) as usize
}

type Files = BTreeMap<&'static str, Vec<u8>>;

/// The next contents for a file, of the size that the original gives it.
fn contents(name: &str, seed: &mut u32) -> Vec<u8> {
    let size = match name.as_bytes()[0..2] {
        [b's', b'e'] => 12,
        [b's', _] => 100,
        _ => 180,
    };
    (0..size).map(|_| random(seed) as u8).collect()
}

/// The contents, without what is not in the file.
fn read(storage: &mut Storage<Flash>, name: &str) -> Option<Vec<u8>> {
    // Twice, to see how far the file goes.
    let (mut a, mut b) = ([0; 200], [1; 200]);
    (storage.read(name, &mut a) && storage.read(name, &mut b))
        .then(|| (0..200).take_while(|&i| a[i] == b[i]).map(|i| a[i]).collect())
}

/// Takes the power away in the change, and looks at all files after the next start.
fn cut(
    mut disk: Vec<u8>,
    (at, bytes): &(usize, Vec<u8>),
    files: &Files,
    (name, new): (&'static str, Option<&[u8]>),
    seed: &mut u32,
) {
    let done = random(seed) % (bytes.len() + 1);
    disk[*at..][..done].copy_from_slice(&bytes[..done]);
    // Some bits of the next bytes did change already.
    for (old, new) in disk[*at..].iter_mut().zip(bytes).skip(done).take(random(seed) % 20) {
        let bits = random(seed) as u8;
        *old = *old & bits | new & !bits;
    }
    let mut storage = start(&disk);
    assert!(storage.memory.changes.is_empty(), "erased all files");
    for other in NAMES {
        let (now, old) = (read(&mut storage, other), files.get(other));
        // A file that is new is empty at first, as in the original.
        let written = now.as_deref() == new || old.is_none() && now == Some(vec![]);
        assert!(now.as_ref() == old || other == name && written, "{other} while writing {name}");
    }
    // The next write must work too.
    let mut files = files.clone();
    for name in [name, NAMES[random(seed) % NAMES.len()]] {
        let next = contents(name, seed);
        assert!(storage.write(name, &next));
        files.insert(name, next);
    }
    let mut storage = start(&storage.memory.bytes);
    for other in NAMES {
        assert!(read(&mut storage, other).as_ref() == files.get(other), "{other} after {name}");
    }
}

#[test]
fn survives_power_cuts() {
    let mut seed = 1;
    let mut files = Files::new();
    let mut disk = vec![0xff; BLOCKS * BLOCK];
    let mut storage = start(&disk);
    let (mut cuts, mut moves, mut blocks) = (0, 0, vec![]);

    for i in 0..40_000 {
        // The first start is a write too.
        let mut name = "";
        let mut new = None;
        if i > 0 {
            name = NAMES[random(&mut seed) % NAMES.len()];
            if random(&mut seed).is_multiple_of(4) {
                storage.remove(name);
            } else {
                let next = contents(name, &mut seed);
                assert!(storage.write(name, &next));
                new = Some(next);
            }
        }
        let changes = mem::take(&mut storage.memory.changes);

        let mut fresh = false;
        for (at, _) in &changes {
            if !blocks.contains(&(at / BLOCK)) {
                blocks.push(at / BLOCK);
                fresh = true;
            }
        }
        moves += fresh as usize;
        // All the writes that go to another block, and some of the others.
        let look = i > 0 && (i < 100 || fresh || random(&mut seed).is_multiple_of(500));
        for change in &changes {
            if look {
                for _ in 0..8 {
                    cut(disk.clone(), change, &files, (name, new.as_deref()), &mut seed);
                }
                cuts += 8;
            }
            disk[change.0..][..change.1.len()].copy_from_slice(&change.1);
        }
        files.remove(name);
        files.extend(new.map(|new| (name, new)));
    }
    assert!(cuts > 1000 && moves > 5, "{cuts} {moves}");
    assert!(disk == storage.memory.bytes);
}

#[test]
fn the_end_of_a_longer_file_stays() {
    let mut storage = start(&[0xff; BLOCKS * BLOCK]);
    assert!(read(&mut storage, "settings").is_none());
    assert!(storage.write("settings", &[1; 20]));
    assert!(storage.write("settings", &[2; 12]));
    assert_eq!(read(&mut storage, "settings").unwrap(), [[2; 12].as_slice(), &[1; 8]].concat());
    storage.format();
    assert!(read(&mut storage, "settings").is_none());
}

/// The files can be lost here, but it must not stop or hang.
#[test]
fn goes_on_after_any_damage() {
    let mut seed = 2;
    let mut storage = start(&[0xff; BLOCKS * BLOCK]);
    for _ in 0..2000 {
        let name = NAMES[random(&mut seed) % NAMES.len()];
        storage.write(name, &contents(name, &mut seed));
        let mut disk = storage.memory.bytes;
        let size = [1, 100, 2 * BLOCK][random(&mut seed) % 3];
        let at = random(&mut seed) % (6 * BLOCK);
        for byte in &mut disk[at..at + size] {
            *byte = [0, 0xff, random(&mut seed) as u8][random(&mut seed) % 3];
        }
        storage = start(&disk);
        for name in NAMES {
            read(&mut storage, name);
        }
    }
}

#[test]
fn goes_on_without_any_flash() {
    struct Nothing(u8);
    impl Memory for Nothing {
        fn read(&mut self, _at: usize, bytes: &mut [u8]) {
            bytes.fill(self.0);
        }
        fn program(&mut self, _at: usize, _bytes: &[u8]) {}
        fn erase(&mut self, _at: usize) {}
    }
    for byte in [0, 0x55, 0xff] {
        let mut storage = Storage::mount(Nothing(byte));
        assert!(!storage.write("settings", &[1; 12]));
        assert!(!storage.read("settings", &mut [0; 12]));
        storage.format();
    }
}

#[test]
fn can_look_without_changing_anything() {
    let empty = Flash { bytes: vec![0xff; BLOCKS * BLOCK], changes: vec![] };
    assert!(Storage::find(empty).is_none());
    let mut storage = start(&vec![0xff; BLOCKS * BLOCK]);
    storage.write("settings", &[7; 12]);
    storage.memory.changes.clear();
    let mut found = Storage::find(storage.memory).unwrap();
    assert_eq!(read(&mut found, "settings"), Some(vec![7; 12]));
    assert_eq!(read(&mut found, "state_0"), None);
    assert!(found.memory.changes.is_empty());
}
