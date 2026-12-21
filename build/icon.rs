//! Adapted from the original Windows build script. Emit a COFF resource
//! object directly so cross-builds do not require rc.exe or windres.

use std::path::PathBuf;

const ICO: &str = "assets/WhipTheClanker.ico";
const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const LANG: u32 = 0x0409;
fn u16le(v: &mut Vec<u8>, x: u16) {
    v.extend_from_slice(&x.to_le_bytes());
}
fn u32le(v: &mut Vec<u8>, x: u32) {
    v.extend_from_slice(&x.to_le_bytes());
}

/// IMAGE_RESOURCE_DIRECTORY with `n` id entries (id, offset | subdir flag).
fn directory(v: &mut Vec<u8>, entries: &[(u32, u32)]) {
    v.extend_from_slice(&[0; 12]); // characteristics, timestamp, version
    u16le(v, 0); // named entries
    u16le(v, entries.len() as u16);
    for &(id, off) in entries {
        u32le(v, id);
        u32le(v, off);
    }
}

/// A COFF object with one `.rsrc` section holding `res` (type, id, data),
/// sorted by type then id.
fn rsrc_object(res: &[(u32, u32, Vec<u8>)]) -> Vec<u8> {
    let mut types: Vec<u32> = res.iter().map(|r| r.0).collect();
    types.dedup();
    // layout: root dir, one name dir per type, one language dir per resource,
    // data entries, then the data
    let dir_size = |n: usize| (16 + 8 * n) as u32;
    let mut off = dir_size(types.len());
    let name_dirs: Vec<u32> = types
        .iter()
        .map(|t| {
            let o = off;
            off += dir_size(res.iter().filter(|r| r.0 == *t).count());
            o
        })
        .collect();
    let lang_dirs: Vec<u32> = res
        .iter()
        .map(|_| {
            let o = off;
            off += dir_size(1);
            o
        })
        .collect();
    let data_entries: Vec<u32> = res
        .iter()
        .map(|_| {
            let o = off;
            off += 16;
            o
        })
        .collect();
    let data: Vec<u32> = res
        .iter()
        .map(|r| {
            off = (off + 7) & !7;
            let o = off;
            off += r.2.len() as u32;
            o
        })
        .collect();

    const SUBDIR: u32 = 0x8000_0000;
    let mut s = Vec::new();
    directory(
        &mut s,
        &types
            .iter()
            .zip(&name_dirs)
            .map(|(&t, &o)| (t, o | SUBDIR))
            .collect::<Vec<_>>(),
    );
    for &t in &types {
        let e: Vec<(u32, u32)> = res
            .iter()
            .zip(&lang_dirs)
            .filter(|(r, _)| r.0 == t)
            .map(|(r, &o)| (r.1, o | SUBDIR))
            .collect();
        directory(&mut s, &e);
    }
    for &o in &data_entries {
        directory(&mut s, &[(LANG, o)]);
    }
    let mut relocs = Vec::new(); // offsets of the RVA fields the linker must fix
    for (r, &d) in res.iter().zip(&data) {
        relocs.push(s.len() as u32);
        u32le(&mut s, d); // section offset now, RVA once linked (ADDR32NB)
        u32le(&mut s, r.2.len() as u32);
        u32le(&mut s, 0); // code page
        u32le(&mut s, 0);
    }
    for (r, &d) in res.iter().zip(&data) {
        s.resize(d as usize, 0);
        s.extend_from_slice(&r.2);
    }
    s.resize((s.len() + 3) & !3, 0);

    let raw_at = 20 + 40;
    let reloc_at = raw_at + s.len() as u32;
    let sym_at = reloc_at + 10 * relocs.len() as u32;
    let mut o = Vec::new();
    // IMAGE_FILE_HEADER
    // COFF machine and image-relative relocation type.
    let (machine, relocation) = match std::env::var("CARGO_CFG_TARGET_ARCH").unwrap().as_str() {
        "x86_64" => (0x8664, 3),
        "x86" => (0x14c, 7),
        "aarch64" => (0xaa64, 2),
        "arm" => (0x1c4, 2),
        arch => panic!("Unsupported Windows architecture: {arch}"),
    };
    u16le(&mut o, machine);
    u16le(&mut o, 1); // sections
    u32le(&mut o, 0); // timestamp
    u32le(&mut o, sym_at);
    u32le(&mut o, 1); // symbols
    u16le(&mut o, 0); // optional header size
    u16le(&mut o, 0);
    // section header
    o.extend_from_slice(b".rsrc\0\0\0");
    u32le(&mut o, 0);
    u32le(&mut o, 0);
    u32le(&mut o, s.len() as u32);
    u32le(&mut o, raw_at);
    u32le(&mut o, reloc_at);
    u32le(&mut o, 0);
    u16le(&mut o, relocs.len() as u16);
    u16le(&mut o, 0);
    u32le(&mut o, 0x4030_0040); // initialized data, 4-byte aligned, readable
    o.extend_from_slice(&s);
    for r in relocs {
        u32le(&mut o, r);
        u32le(&mut o, 0); // symbol 0: the section
        u16le(&mut o, relocation);
    }
    // symbol table: the section symbol, then an empty string table
    o.extend_from_slice(b".rsrc\0\0\0");
    u32le(&mut o, 0); // value
    u16le(&mut o, 1); // section number
    u16le(&mut o, 0); // type
    o.push(3); // storage class: static
    o.push(0); // aux symbols
    u32le(&mut o, 4);
    o
}

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

pub fn embed() {
    println!("cargo:rerun-if-changed={ICO}");
    let path = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join(ICO);
    let ico =
        std::fs::read(&path).unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    assert!(
        ico.len() >= 6 && le16(&ico, 0) == 0 && le16(&ico, 2) == 1,
        "{ICO} is not an .ico file"
    );
    let count = le16(&ico, 4) as usize;
    assert!(
        count > 0 && ico.len() >= 6 + 16 * count,
        "{ICO} has a broken directory"
    );

    // .ico entry: w, h, colours, reserved, planes, bpp, size, file offset (16 bytes).
    // The group resource uses the same first 12 bytes, then a resource id (14 bytes).
    let mut res = Vec::new();
    let mut group = vec![0, 0, 1, 0]; // GRPICONDIR: reserved, type 1 (icon), count
    u16le(&mut group, count as u16);
    for i in 0..count {
        let e = 6 + 16 * i;
        let (size, offset) = (le32(&ico, e + 8) as usize, le32(&ico, e + 12) as usize);
        let image = ico
            .get(offset..offset + size)
            .unwrap_or_else(|| panic!("{ICO}: image {i} lies outside the file"));
        let id = i as u16 + 1;
        group.extend_from_slice(&ico[e..e + 12]);
        u16le(&mut group, id);
        res.push((RT_ICON, id as u32, image.to_vec()));
    }
    res.push((RT_GROUP_ICON, 1, group));

    let path = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("icon_rsrc.o");
    std::fs::write(&path, rsrc_object(&res)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
