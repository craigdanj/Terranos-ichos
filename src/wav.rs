//! WAV files through ichos-io, in the interleaved form the engine uses.

use std::path::Path;

/// Interleaved samples read from a file.
pub struct AudioFile {
    pub sample_rate: u32,
    pub channels: u16,
    pub samples: Vec<f32>,
}

/// Reads a WAV file, refusing files larger than `max_bytes`.
pub fn read(path: impl AsRef<Path>, max_bytes: u64) -> Result<AudioFile, String> {
    let path = path.as_ref();
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > max_bytes {
        return Err(format!("{} is too large ({len} bytes)", path.display()));
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let (spec, planar) = ichos::io::WavReader::parse(&bytes).map_err(|e| e.to_string())?;
    let frames = planar.first().map_or(0, Vec::len);
    let mut samples = Vec::with_capacity(frames * planar.len());
    for i in 0..frames {
        for c in &planar {
            samples.push(c[i]);
        }
    }
    Ok(AudioFile { sample_rate: spec.sample_rate, channels: spec.channels, samples })
}

/// Writes interleaved samples as a 32-bit float WAV.
pub fn write(
    path: impl AsRef<Path>,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> Result<(), String> {
    let file = std::fs::File::create(path.as_ref()).map_err(|e| e.to_string())?;
    let mut w = ichos::io::WavWriter::new(
        std::io::BufWriter::new(file),
        sample_rate,
        channels,
        ichos::io::SampleFormat::Float32,
    )
    .map_err(|e| e.to_string())?;
    w.write_interleaved(samples).map_err(|e| e.to_string())?;
    w.finish().map_err(|e| e.to_string())?;
    Ok(())
}
