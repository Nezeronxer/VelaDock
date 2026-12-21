// Uncompressed mono PCM16, shared by WASAPI recording and the silent QA playlist.
pub fn header(rate: u32, size: u32) -> [u8; 44] {
    let mut bytes =
        *b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\0\0\0\0\0\0\0\0\x02\0\x10\0data\0\0\0\0";
    bytes[4..8].copy_from_slice(&(size + 36).to_le_bytes());
    bytes[24..28].copy_from_slice(&rate.to_le_bytes());
    bytes[28..32].copy_from_slice(&(rate * 2).to_le_bytes());
    bytes[40..44].copy_from_slice(&size.to_le_bytes());
    bytes
}

#[test]
fn riff_sizes() {
    let bytes = header(16000, 32000);
    assert_eq!(&bytes[..4], b"RIFF");
    assert_eq!(&bytes[4..8], &32036u32.to_le_bytes());
    assert_eq!(&bytes[28..32], &32000u32.to_le_bytes());
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(&bytes[40..44], &32000u32.to_le_bytes());
}
