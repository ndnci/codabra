//! The built-in target packs are embedded with `include_dir!`, which Cargo does not track:
//! rebuild when any file of `targets/` changes.

fn main() {
    println!("cargo:rerun-if-changed=../../targets");
}
