//! Builds ETSI's speech coder and decoder from a folder outside this project (see tools/fetch-codec.ps1).
//! The originals are never edited: copies in the build folder get two changes,
//! lower case file names and a 32 bit `Word32` on every platform.

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=SHACKLINE_CODEC_DIR");
    println!("cargo:rerun-if-changed=shim.c");
    let source = env::var_os("SHACKLINE_CODEC_DIR").map(PathBuf::from).unwrap_or_else(|| {
        let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).expect("no home folder");
        PathBuf::from(home).join(".shackline").join("etsi-codec").join("C-CODE")
    });
    println!("cargo:rerun-if-changed={}", source.display());
    let entries = fs::read_dir(&source).unwrap_or_else(|e| {
        panic!("ETSI codec source not found in {} ({e}). Run tools/fetch-codec.ps1 first.", source.display())
    });

    let copy = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("etsi");
    fs::create_dir_all(&copy).unwrap();
    for entry in entries {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if name.ends_with(".c") || name.ends_with(".h") || name.ends_with(".tab") {
            fs::write(copy.join(name), fs::read(entry.path()).unwrap()).unwrap();
        }
    }

    // `long` is 64 bits on most 64 bit systems and the codec fails there.
    let header = copy.join("source.h");
    let text = String::from_utf8_lossy(&fs::read(&header).expect("source.h missing")).into_owned();
    assert_eq!(text.matches("typedef long  Word32;").count(), 1, "source.h is not the expected version");
    fs::write(&header, text.replace("typedef long  Word32;", "typedef int  Word32;")).unwrap();

    // Both sides declare these two variables. Leave the decoder's as the definition;
    // shim.c keeps a copy for each side.
    let coder = copy.join("scod_tet.c");
    let mut text = String::from_utf8_lossy(&fs::read(&coder).expect("scod_tet.c missing")).into_owned();
    for name in ["last_ener_cod", "last_ener_pit"] {
        let line = format!("\nWord16 {name};");
        assert_eq!(text.matches(&line).count(), 1, "scod_tet.c is not the expected version");
        text = text.replace(&line, &format!("\nextern Word16 {name};"));
    }
    fs::write(&coder, text).unwrap();

    let mut build = cc::Build::new();
    build.include(&copy).warnings(false).opt_level(2).file("shim.c");
    for file in ["scod_tet.c", "sdec_tet.c", "sub_sc_d.c", "sub_dsp.c", "fbas_tet.c", "fexp_tet.c", "fmat_tet.c", "tetra_op.c"] {
        build.file(copy.join(file));
    }
    // The codec's short global names would otherwise collide with the C library (`round` above all).
    for name in ["round", "add", "sub", "mult", "negate", "shl", "shr", "pow2", "Log2", "inv_sqrt", "norm_l", "norm_s", "Overflow", "Carry"] {
        build.define(name, format!("etsi_{name}").as_str());
    }
    build.compile("etsi_tetra_codec");
}
