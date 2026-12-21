//! A silent in-memory Windows playlist to exercise real media controls without external accounts.
use windows::{
    Media::{Core::MediaSource, MediaPlaybackType, Playback::*},
    Storage::Streams::*,
    core::{HSTRING, Result},
};

fn stream(bytes: &[u8]) -> Result<InMemoryRandomAccessStream> {
    let stream = InMemoryRandomAccessStream::new()?;
    let out = DataWriter::CreateDataWriter(&stream.GetOutputStreamAt(0)?)?;
    out.WriteBytes(bytes)?;
    out.StoreAsync()?.join()?;
    out.DetachStream()?;
    stream.Seek(0)?;
    Ok(stream)
}

pub fn playing() -> Result<(MediaPlayer, MediaPlaybackList)> {
    use windows::Win32::System::WinRT::*;
    unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
    let mut wave = Vec::new();
    let size = 8000u32 * 2 * 90;
    wave.extend_from_slice(b"RIFF");
    wave.extend((size + 36).to_le_bytes());
    wave.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wave.extend(8000u32.to_le_bytes());
    wave.extend(16000u32.to_le_bytes());
    wave.extend_from_slice(b"\x02\0\x10\0data");
    wave.extend(size.to_le_bytes());
    wave.resize(44 + size as usize, 0);
    let player = MediaPlayer::new()?;
    let playlist = MediaPlaybackList::new()?;
    for (i, title) in ["Northern Sky", "Night Crossing", "Blue Horizon"]
        .iter()
        .enumerate()
    {
        let source = MediaSource::CreateFromStream(&stream(&wave)?, &HSTRING::from("audio/wav"))?;
        let item = MediaPlaybackItem::Create(&source)?;
        let props = item.GetDisplayProperties()?;
        props.SetType(MediaPlaybackType::Music)?;
        props.MusicProperties()?.SetTitle(&HSTRING::from(*title))?;
        props
            .MusicProperties()?
            .SetArtist(&HSTRING::from("VelaDock QA"))?;
        let art = image::RgbImage::from_fn(144, 144, |x, y| {
            let color = if (x as i32 - 90).pow(2) + (y as i32 - 45).pow(2) < 450 {
                [250, 221, 142]
            } else if y > 78 + x.abs_diff(93) * 2 / 5 || y > 100 + x.abs_diff(22) / 2 {
                [25, 27, 63]
            } else {
                [(50 + y) as u8, 100 + ((x / 3) as u8), 220 - i as u8 * 65]
            };
            image::Rgb(color)
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        art.write_to(&mut bytes, image::ImageFormat::Png).unwrap();
        props.SetThumbnail(&RandomAccessStreamReference::CreateFromStream(&stream(
            bytes.get_ref(),
        )?)?)?;
        item.ApplyDisplayProperties(&props)?;
        playlist.Items()?.Append(&item)?;
    }
    playlist.SetAutoRepeatEnabled(true)?;
    player.SetSource(&playlist)?;
    player.Play()?;
    Ok((player, playlist))
}
