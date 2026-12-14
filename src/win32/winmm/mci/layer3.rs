//! MPEG Layer-3 sound, as an AVI file's audio stream has it
//! (MPEGLAYER3WAVEFORMAT): its frames one after another, which
//! DirectShow's MPEG Layer-3 decoder filter (`l3codecx.ax`) decodes to
//! 16-bit PCM of the stream's rate and channels. symphonia's decoder,
//! which CD images' MP3 tracks use too (`cdrom::decoded`), stands in for
//! it.

/// The sample rate, the channels and the 16-bit PCM of the Layer-3
/// frames `data`: None when nothing in it decodes, or without the
/// decoder (the `cdaudio` feature).
#[cfg(feature = "cdaudio")]
pub fn decode(data: Vec<u8>) -> Option<(u32, u16, Vec<u8>)> {
    use symphonia::core::codecs::audio::AudioDecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::probe::Hint;
    use symphonia::core::formats::{FormatOptions, TrackType};
    use symphonia::core::io::{MediaSourceStream, MediaSourceStreamOptions};
    use symphonia::core::meta::MetadataOptions;

    let source = Box::new(std::io::Cursor::new(data));
    let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut reader = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .ok()?;
    let track = reader.default_track(TrackType::Audio)?;
    let params = track.codec_params.as_ref()?.audio()?.clone();
    let track_id = track.id;
    let rate = params.sample_rate?;
    let channels = params.channels.as_ref().map_or(2, |c| c.count());
    if !(1..=2).contains(&channels) {
        return None;
    }
    // Every frame's samples. symphonia's gapless playback, on by default,
    // would trim the encoder delay that a LAME tag gives and, in a stream
    // without a Xing or Info header, every frame past the count it
    // estimates from the first frames' bitrate, which cuts off the end of
    // VBR sound.
    let options = AudioDecoderOptions::default().gapless(false);
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &options)
        .ok()?;
    let mut samples: Vec<i16> = Vec::new();
    let mut pcm = Vec::new();
    let mut decoded = false;
    while let Ok(Some(packet)) = reader.next_packet() {
        if packet.track_id != track_id {
            continue;
        }
        samples.clear();
        match decoder.decode(&packet) {
            Ok(buffer) => {
                buffer.copy_to_vec_interleaved::<i16>(&mut samples);
                decoded = true;
            }
            // A frame that doesn't decode is its length of silence, which
            // keeps the sound after it in step with the pictures, as an
            // ADPCM block that doesn't decode does (avi.rs).
            Err(Error::DecodeError(_)) => {
                samples.resize(packet.dur.get() as usize * channels, 0);
            }
            Err(_) => break,
        }
        pcm.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    }
    (decoded && !pcm.is_empty()).then_some((rate, channels as u16, pcm))
}

#[cfg(not(feature = "cdaudio"))]
pub fn decode(_data: Vec<u8>) -> Option<(u32, u16, Vec<u8>)> {
    None
}
