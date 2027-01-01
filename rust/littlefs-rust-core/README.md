# littlefs-rust-core

Version 0.1.0 from [crates.io](https://crates.io/crates/littlefs-rust-core), without its tests, and
with what the original littlefs 2.1 has and the port forgot:

- `dir/commit.rs`: each commit gets the checksum of the next page (`LFS_TYPE_FCRC`). Without it
  each write erases a block and writes everything that is in it again.
- `dir/commit.rs`: `lfs_dir_splittingcompact` checks again if the first half needs another split.
- `file/ops.rs`: `lfs_file_close_` forgets the file when its last write fails too.
- `util.rs`: `lfs_alignup` runs over for an erased revision, which stops a debug build.
- `dir/fetch.rs`: the same for the place of a file after one that is removed.
