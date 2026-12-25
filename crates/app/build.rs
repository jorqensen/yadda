//! Puts our icons in the exe, by writing the compiled resource file (`.res`) that the linker takes.

use std::path::{Path, PathBuf};
use std::{env, fs};

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;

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
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("icons.res");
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
