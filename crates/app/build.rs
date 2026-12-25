//! Puts our icons and name in the exe, by writing the compiled resource file (`.res`) that the linker takes.

use std::path::{Path, PathBuf};
use std::{env, fs};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;

/// GPUI gives its windows icon 1, and Explorer shows the first one. The tray's are named in `main.rs`.
const ICONS: [(u16, &str); 3] = [
    (1, "yadda.ico"),
    (2, "tray-on-dark.ico"),
    (3, "tray-on-light.ico"),
];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let dir = Path::new("../../branding/kit/icons");
    // A `.res` file starts with an empty resource.
    let mut res = Vec::new();
    add_resource(&mut res, 0, 0, &[]);
    let mut next_image = 1;
    for (id, name) in ICONS {
        let path = dir.join(name);
        println!("cargo:rerun-if-changed={}", path.display());
        let ico =
            fs::read(&path).unwrap_or_else(|e| panic!("couldn't read {}: {e}", path.display()));
        add_icon(&mut res, id, &ico, &mut next_image);
    }
    add_resource(&mut res, RT_VERSION, 1, &version_info());
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("app.res");
    fs::write(&out, res).expect("couldn't write the resource file");
    println!("cargo:rustc-link-arg-bins={}", out.display());
}

/// Adds each image in `ico`, and the group `id` that lists them.
fn add_icon(res: &mut Vec<u8>, id: u16, ico: &[u8], next_image: &mut u16) {
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut group = ico[..6].to_vec();
    for entry in ico[6..].as_chunks::<16>().0.iter().take(count) {
        let field = |at: usize| {
            u32::from_le_bytes([entry[at], entry[at + 1], entry[at + 2], entry[at + 3]]) as usize
        };
        let (size, offset) = (field(8), field(12));
        add_resource(res, RT_ICON, *next_image, &ico[offset..offset + size]);
        // The same as in the file, but with the image's id instead of its offset.
        group.extend(&entry[..12]);
        group.extend(next_image.to_le_bytes());
        *next_image += 1;
    }
    add_resource(res, RT_GROUP_ICON, id, &group);
}

/// A `VS_VERSIONINFO`: the name and version that Task Manager, Explorer and the tray settings show.
fn version_info() -> Vec<u8> {
    let version = env::var("CARGO_PKG_VERSION").expect("cargo sets CARGO_PKG_VERSION");
    let mut parts = version.split('.').map(|n| n.parse::<u32>().unwrap_or(0));
    let mut part = || parts.next().unwrap_or(0);
    let (high, low) = (part() << 16 | part(), part() << 16);
    // Signature, struct version, file and product version, flags, Windows, app, no date.
    let fixed = [
        0xfeef_04bd,
        0x1_0000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x4_0004,
        1,
        0,
        0,
        0,
    ];
    let fixed: Vec<u8> = fixed.iter().flat_map(|n: &u32| n.to_le_bytes()).collect();

    let strings = [
        ("FileDescription", "Yadda"),
        ("ProductName", "Yadda"),
        ("OriginalFilename", "yadda.exe"),
        ("FileVersion", &version),
        ("ProductVersion", &version),
    ]
    .map(|(key, value)| {
        let value = utf16(value);
        version_block(key, true, value.len() / 2, &value, &[])
    });
    // US English, in Unicode.
    let table = version_block("040904b0", true, 0, &[], &strings);
    let strings = version_block("StringFileInfo", true, 0, &[], &[table]);
    let language = version_block("Translation", false, 4, &[0x09, 0x04, 0xb0, 0x04], &[]);
    let languages = version_block("VarFileInfo", true, 0, &[], &[language]);
    let children = [strings, languages];
    version_block("VS_VERSION_INFO", false, fixed.len(), &fixed, &children)
}

/// `value_len` counts UTF-16 units for text and bytes otherwise.
fn version_block(
    key: &str,
    text: bool,
    value_len: usize,
    value: &[u8],
    children: &[Vec<u8>],
) -> Vec<u8> {
    // The total length, filled in below.
    let mut block = vec![0, 0];
    block.extend((value_len as u16).to_le_bytes());
    block.extend(u16::from(text).to_le_bytes());
    block.extend(utf16(key));
    for part in std::iter::once(value).chain(children.iter().map(Vec::as_slice)) {
        if !part.is_empty() {
            block.resize(block.len().next_multiple_of(4), 0);
            block.extend(part);
        }
    }
    let len = block.len() as u16;
    block[..2].copy_from_slice(&len.to_le_bytes());
    block
}

/// With the ending zero.
fn utf16(text: &str) -> Vec<u8> {
    let units = text.encode_utf16().chain([0]);
    units.flat_map(u16::to_le_bytes).collect()
}

/// A `RESOURCEHEADER` with numeric type and name, then the data.
fn add_resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    const HEADER_SIZE: u32 = 32;
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(HEADER_SIZE.to_le_bytes());
    for number in [kind, id] {
        res.extend(0xffff_u16.to_le_bytes());
        res.extend(number.to_le_bytes());
    }
    // Versions, flags, language and characteristics.
    res.extend([0; 16]);
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}
