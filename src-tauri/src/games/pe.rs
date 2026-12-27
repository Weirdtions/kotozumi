use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

pub fn detect(path: impl AsRef<Path>) -> &'static str {
    if !path.as_ref().is_file() {
        return "unknown";
    }
    let Ok(mut file) = File::open(path) else {
        return "unknown";
    };
    parse(&mut file).unwrap_or("unknown")
}

fn parse(file: &mut (impl Read + Seek)) -> Option<&'static str> {
    let mut dos = [0; 64];
    file.read_exact(&mut dos).ok()?;
    if &dos[..2] != b"MZ" {
        return None;
    }
    let offset = u32::from_le_bytes(dos[60..].try_into().ok()?);
    if offset < 64 {
        return None;
    }
    file.seek(SeekFrom::Start(offset.into())).ok()?;
    let mut pe = [0; 26];
    file.read_exact(&mut pe).ok()?;
    if &pe[..4] != b"PE\0\0" {
        return None;
    }
    match (&pe[4..6], &pe[24..]) {
        ([0x4c, 1], [11, 1]) => Some("x86"),
        ([0x64, 0x86], [11, 2]) => Some("x64"),
        _ => None,
    }
}
#[test]
fn headers() {
    let mut data = [0; 90];
    data[..2].copy_from_slice(b"MZ");
    data[60] = 64;
    data[64..66].copy_from_slice(b"PE");
    for (machine, magic, expected) in [
        ([76, 1], 1, Some("x86")),
        ([100, 134], 2, Some("x64")),
        ([100, 134], 1, None),
    ] {
        data[68..70].copy_from_slice(&machine);
        data[88..].copy_from_slice(&[11, magic]);
        assert_eq!(parse(&mut std::io::Cursor::new(data)), expected);
    }
    data[0] = 0;
    assert_eq!(parse(&mut std::io::Cursor::new(data)), None);
    assert_eq!(parse(&mut std::io::Cursor::new([0; 3])), None);
}
