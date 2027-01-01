//! The files, in the littlefs that the original uses, with the same settings. The port gives the
//! same bytes on the flash as the original's own littlefs does.

use core::{mem, ptr, slice};

use littlefs_rust_core::{
    Lfs, LfsConfig, LfsFile, LfsFileConfig, lfs_file_close, lfs_file_opencfg, lfs_file_read,
    lfs_file_write, lfs_format, lfs_mount, lfs_remove, lfs_type::lfs_open_flags::*, lfs_unmount,
};

/// Bytes that are erased at once.
pub const BLOCK: usize = 4096;
/// Bytes that are written at once.
pub const PAGE: usize = 256;
pub const BLOCKS: usize = 64;

/// The part of the flash with the files. Like the original's, it cannot report errors: littlefs
/// reads back what it writes.
pub trait Memory {
    fn read(&mut self, at: usize, bytes: &mut [u8]);
    /// Whole [`PAGE`]s.
    fn program(&mut self, at: usize, bytes: &[u8]);
    /// One [`BLOCK`].
    fn erase(&mut self, at: usize);
}

pub struct Storage<M> {
    pub memory: M,
    lfs: Lfs,
    read: [u8; BLOCK],
    program: [u8; BLOCK],
    file: [u8; BLOCK],
    lookahead: [u32; 4],
}

impl<M: Memory> Storage<M> {
    /// Erases all files if there is no working file system, as the original does.
    pub fn mount(memory: M) -> Self {
        let mut storage = Self::new(memory);
        if storage.run(lfs_mount) != 0 {
            storage.run(lfs_format);
            storage.run(lfs_mount);
        }
        storage
    }

    /// Changes nothing. `None` if there is no working file system.
    pub fn find(memory: M) -> Option<Self> {
        let mut storage = Self::new(memory);
        (storage.run(lfs_mount) == 0).then_some(storage)
    }

    fn new(memory: M) -> Self {
        Self {
            memory,
            // SAFETY: numbers and null pointers, all without meaning until `lfs_mount`.
            lfs: unsafe { mem::zeroed() },
            read: [0; BLOCK],
            program: [0; BLOCK],
            file: [0; BLOCK],
            lookahead: [0; 4],
        }
    }

    pub fn format(&mut self) {
        self.run(|lfs, _| lfs_unmount(lfs));
        self.run(lfs_format);
        self.run(lfs_mount);
    }

    /// Fills the start of `bytes` with the file, as far as it goes. False if it cannot be opened.
    pub fn read(&mut self, name: &str, bytes: &mut [u8]) -> bool {
        self.open(name, LFS_O_RDONLY, |lfs, file| {
            lfs_file_read(lfs, file, bytes.as_mut_ptr().cast(), bytes.len() as u32);
        })
    }

    /// Writes from the start of the file, and makes it if needed. False if it cannot be opened.
    /// The end of a longer file stays.
    pub fn write(&mut self, name: &str, bytes: &[u8]) -> bool {
        self.open(name, LFS_O_WRONLY | LFS_O_CREAT, |lfs, file| {
            lfs_file_write(lfs, file, bytes.as_ptr().cast(), bytes.len() as u32);
        })
    }

    /// Also fine if there is no such file.
    pub fn remove(&mut self, name: &str) {
        self.run(|lfs, _| lfs_remove(lfs, path(name).as_ptr()));
    }

    fn open(&mut self, name: &str, flags: i32, act: impl FnOnce(*mut Lfs, *mut LfsFile)) -> bool {
        let path = path(name);
        let config = LfsFileConfig {
            buffer: (&raw mut self.file).cast(),
            attrs: ptr::null_mut(),
            attr_count: 0,
        };
        self.run(|lfs, _| {
            // SAFETY: numbers and null pointers, all without meaning until it is opened.
            let mut file: LfsFile = unsafe { mem::zeroed() };
            let opened = lfs_file_opencfg(lfs, &mut file, path.as_ptr(), flags, &config) == 0;
            if opened {
                act(lfs, &mut file);
                lfs_file_close(lfs, &mut file);
            }
            opened
        })
    }

    /// littlefs keeps pointers to all that it uses. They are made again for each call, so that
    /// `self` can move in between.
    fn run<T>(&mut self, act: impl FnOnce(*mut Lfs, *const LfsConfig) -> T) -> T {
        let config = LfsConfig {
            context: (&raw mut self.memory).cast(),
            read: Some(read::<M>),
            prog: Some(program::<M>),
            erase: Some(erase::<M>),
            sync: Some(sync),
            read_size: 1,
            prog_size: PAGE as u32,
            block_size: BLOCK as u32,
            block_count: BLOCKS as u32,
            block_cycles: 1000,
            cache_size: BLOCK as u32,
            lookahead_size: 16,
            compact_thresh: 0,
            read_buffer: (&raw mut self.read).cast(),
            prog_buffer: (&raw mut self.program).cast(),
            lookahead_buffer: (&raw mut self.lookahead).cast(),
            name_max: 0,
            file_max: 0,
            attr_max: 0,
            metadata_max: 0,
            inline_max: 0,
        };
        self.lfs.cfg = &config;
        self.lfs.rcache.buffer = config.read_buffer.cast();
        self.lfs.pcache.buffer = config.prog_buffer.cast();
        self.lfs.lookahead.buffer = config.lookahead_buffer.cast();
        act(&mut self.lfs, &config)
    }
}

/// Ends with a zero, as C wants it.
fn path(name: &str) -> [u8; 16] {
    let mut path = [0; 16];
    path[..name.len()].copy_from_slice(name.as_bytes());
    assert!(path[15] == 0);
    path
}

unsafe extern "C" fn read<M: Memory>(
    config: *const LfsConfig,
    block: u32,
    offset: u32,
    bytes: *mut u8,
    size: u32,
) -> i32 {
    // SAFETY: `run` put the memory there, and littlefs gives room for `size` bytes.
    let (memory, bytes) = unsafe {
        (&mut *(*config).context.cast::<M>(), slice::from_raw_parts_mut(bytes, size as usize))
    };
    memory.read(block as usize * BLOCK + offset as usize, bytes);
    0
}

unsafe extern "C" fn program<M: Memory>(
    config: *const LfsConfig,
    block: u32,
    offset: u32,
    bytes: *const u8,
    size: u32,
) -> i32 {
    // SAFETY: `run` put the memory there, and littlefs gives `size` bytes.
    let (memory, bytes) = unsafe {
        (&mut *(*config).context.cast::<M>(), slice::from_raw_parts(bytes, size as usize))
    };
    memory.program(block as usize * BLOCK + offset as usize, bytes);
    0
}

unsafe extern "C" fn erase<M: Memory>(config: *const LfsConfig, block: u32) -> i32 {
    // SAFETY: `run` put the memory there.
    let memory = unsafe { &mut *(*config).context.cast::<M>() };
    memory.erase(block as usize * BLOCK);
    0
}

extern "C" fn sync(_: *const LfsConfig) -> i32 {
    0
}
