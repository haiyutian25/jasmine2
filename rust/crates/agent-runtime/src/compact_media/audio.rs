//! Based on OpenAI Codex utils/audio, Apache-2.0. Adapted to the Android
//! runtime's media representation, synchronous cache and protocol decoder.
use super::ProbeCache;
use crate::token_utils::approx_token_count;
use agent_protocol::MediaPart;
use agent_protocols::media::decode_audio;
use std::io::Cursor;
use symphonia::core::codecs::audio::well_known::CODEC_ID_OPUS;
use symphonia::core::formats::FormatOptions;
use symphonia::core::formats::TrackType;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::well_known::FORMAT_ID_ISOMP4;
use symphonia::core::formats::well_known::FORMAT_ID_MKV;
use symphonia::core::formats::well_known::FORMAT_ID_WAVE;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

mod mp4;
mod wav;
const RESPONSES_SAMPLE_RATE: u64 = 24_000;
const MAX_SAMPLES: u64 = 1_200 * RESPONSES_SAMPLE_RATE;

#[derive(Clone, Copy)]
enum Measurement {
    Probed(u64),
    Recovered(u64),
    Unmeasured,
    // Responses sends only the placeholder text for this part. It cannot
    // displace recordings or compete for attribution of a provider error.
    Omitted(&'static str),
}

// A recovered RIFF length counts toward context but never relaxes admission.
fn probe(url: &str) -> Measurement {
    static CACHE: ProbeCache<Measurement> = ProbeCache::new();
    CACHE.get(url, 128, || {
        let (mime, bytes) = match decode_audio(url) {
            Ok(decoded) => decoded,
            Err(text) => return Measurement::Omitted(text),
        };
        if let Some(samples) = decoded_sample_count(mime, &bytes) {
            return Measurement::Probed(samples);
        }
        if mime == "audio/wav" {
            return short_pcm16_riff_samples(&bytes)
                .map_or(Measurement::Unmeasured, Measurement::Recovered);
        }
        Measurement::Unmeasured
    })
}

pub(super) fn omission(part: &MediaPart) -> Option<&'static str> {
    if let MediaPart::Audio { audio_url, .. } = part {
        if let Measurement::Omitted(text) = probe(audio_url) {
            return Some(text);
        }
    }
    None
}

pub(super) fn submitted(part: &MediaPart) -> bool {
    part.is_audio() && omission(part).is_none()
}

fn file_samples(duration_ms: Option<u64>) -> u64 {
    duration_ms
        .filter(|ms| *ms > 0)
        .map(|ms| ms.saturating_mul(24))
        .unwrap_or(MAX_SAMPLES)
}

pub(super) fn tokens(part: &MediaPart) -> usize {
    let samples = match part {
        MediaPart::AudioFile { duration_ms, .. } => file_samples(*duration_ms).min(MAX_SAMPLES),
        MediaPart::Audio { audio_url, .. } => match probe(audio_url) {
            Measurement::Probed(samples) | Measurement::Recovered(samples) => samples,
            _ => return approx_token_count(audio_url).min(12_000),
        },
        _ => return 0,
    };
    usize::try_from(samples.div_ceil(RESPONSES_SAMPLE_RATE / 10)).unwrap_or(usize::MAX)
}

pub(super) fn pcm_bytes(part: &MediaPart) -> u64 {
    let samples = match part {
        MediaPart::AudioFile { duration_ms, .. } => file_samples(*duration_ms),
        MediaPart::Audio { audio_url, .. } => match probe(audio_url) {
            Measurement::Probed(samples) if samples > 0 => samples,
            Measurement::Omitted(_) => return 0,
            _ => MAX_SAMPLES,
        },
        _ => return 0,
    };
    samples.saturating_mul(2)
}

pub(super) fn exceeds_recording_limit(part: &MediaPart) -> bool {
    pcm_bytes(part) > MAX_SAMPLES * 2
}

// Round once, after scaling the container time base. A round trip through
// floating-point seconds can add a sample even to an exact 24 kHz input.
fn normalized_samples(ticks: u64, numerator: u32, denominator: u32) -> u64 {
    let scaled = u128::from(ticks) * u128::from(numerator) * u128::from(RESPONSES_SAMPLE_RATE);
    u64::try_from(scaled.div_ceil(u128::from(denominator))).unwrap_or(u64::MAX)
}

// Some PCM16 writers omit the four-byte WAVE tag from the RIFF length.
// Restrict recovery to a canonical header with internally consistent frame
// metadata and exactly the declared data payload. Never infer missing samples.
fn short_pcm16_riff_samples(bytes: &[u8]) -> Option<u64> {
    if bytes.len() <= 44
        || &bytes[..4] != b"RIFF"
        || &bytes[8..16] != b"WAVEfmt "
        || &bytes[36..40] != b"data"
    {
        return None;
    }
    let u16_at = |i: usize| u16::from_le_bytes([bytes[i], bytes[i + 1]]);
    let u32_at =
        |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
    let channels = u16_at(22);
    let rate = u32_at(24);
    let stride = u16_at(32);
    let data_len = u32_at(40);
    let size = u32::try_from(bytes.len() - 8).ok()?;
    if u32_at(4) != size - 4
        || u32_at(16) != 16
        || u16_at(20) != 1
        || u16_at(34) != 16
        || channels == 0
        || channels.checked_mul(2) != Some(stride)
        || rate == 0
        || rate.checked_mul(u32::from(stride)) != Some(u32_at(28))
        || data_len != size - 36
        || data_len % u32::from(stride) != 0
    {
        return None;
    }
    let frames = data_len / u32::from(stride);
    Some(normalized_samples(
        u64::from(frames),
        /*numerator*/ 1,
        rate,
    ))
}

fn decoded_sample_count(canonical_mime: &str, bytes: &[u8]) -> Option<u64> {
    let media_source: MediaSourceStream<'_> =
        MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.mime_type(canonical_mime);
    let mut format = match symphonia::default::get_probe().probe(
        &hint,
        media_source,
        FormatOptions::default(),
        MetadataOptions::default(),
    ) {
        Ok(format) => format,
        Err(_) => {
            return None;
        }
    };
    let track = format.default_track(TrackType::Audio)?;
    let timing = track.time_base.zip(track.duration).or_else(|| {
        format
            .media_info()
            .time_base
            .zip(format.media_info().duration)
    });
    let declared = timing.map(|(time_base, duration)| {
        normalized_samples(duration.get(), time_base.numer.get(), time_base.denom.get())
    });
    // FFmpeg cannot fill in the lengths when writing a WAV to a pipe.
    if declared.is_none() && format.format_info().format == FORMAT_ID_WAVE {
        return wav::streamed_sample_count(bytes);
    }
    // An incomplete MP4 fragment can look like clean end-of-stream to the
    // demuxer. Check box boundaries and count samples without reading payloads.
    if format.format_info().format == FORMAT_ID_ISOMP4 {
        return mp4::audio_sample_count(bytes, format.as_ref(), declared);
    }
    let codec = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio());
    if format.format_info().format != FORMAT_ID_MKV
        || codec.is_none_or(|p| p.codec != CODEC_ID_OPUS)
    {
        return declared;
    }
    // Chrome's WebM can omit the duration or advertise only the first cluster.
    if format
        .tracks()
        .iter()
        .filter(|t| t.track_type() == Some(TrackType::Audio))
        .count()
        != 1
    {
        return None;
    }
    let id = track.id;
    let mut samples = 0_u64;
    while let Some(packet) = format.next_packet().ok()? {
        if packet.track_id == id {
            samples = samples.checked_add(opus_packet_samples(&packet.data)?)?;
        }
    }
    (samples > 0)
        .then(|| normalized_samples(samples, /*numerator*/ 1, /*denominator*/ 48_000))
}

/// Sample count at 48 kHz from the Opus TOC (RFC 6716 sections 3.1 and 3.2.5).
fn opus_packet_samples(packet: &[u8]) -> Option<u64> {
    let toc = *packet.first()?;
    let config = usize::from(toc >> 3);
    let samples_per_frame = match config {
        0..=11 => [480, 960, 1920, 2880][config % 4],
        12..=15 => [480, 960][config % 2],
        _ => [120, 240, 480, 960][config % 4],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => u64::from(packet.get(1)? & 0x3f),
    };
    let samples = frames * samples_per_frame;
    (1..=5760).contains(&samples).then_some(samples)
}
