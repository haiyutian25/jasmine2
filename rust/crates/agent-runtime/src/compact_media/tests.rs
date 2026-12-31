use super::*;
use agent_protocol::ProviderError;
use agent_protocol::error::{AudioInputErrorKind, UNKNOWN_INPUT_FILE};

fn upload(name: &str, duration_ms: u64) -> MediaPart {
    MediaPart::AudioFile {
        file_id: "same".into(),
        duration_ms: Some(duration_ms),
        transcript: Some(name.into()),
    }
}

fn user(parts: Vec<MediaPart>) -> Message {
    let mut message = Message::user("");
    message.media = parts;
    message
}

fn rejection(kind: AudioInputErrorKind) -> ProviderError {
    ProviderError::InvalidAudioInput {
        kind,
        message: "rejected".into(),
    }
}

#[test]
fn only_adjacent_matching_labels_are_hidden() {
    let mut message = Message::user("<image>");
    message.media = vec![
        MediaPart::image("i"),
        MediaPart::text("</image>"),
        MediaPart::text("hello"),
        MediaPart::text("<audio name=clip>"),
        upload("speech", 100),
        MediaPart::text("</audio>"),
        MediaPart::text("</audio>"),
        MediaPart::text("<image>"),
        MediaPart::audio_file("a"),
    ];
    assert_eq!(text_content(&message), "hello</audio><image>");
    assert_eq!(
        user_text_parts(&message).collect::<Vec<_>>(),
        ["hello", "</audio>", "<image>"]
    );
}

#[test]
fn original_image_dimensions_contribute_to_request_estimates() {
    let file = |width, height| MediaPart::ImageFile {
        file_id: "i".into(),
        detail: Some("original".into()),
        width,
        height,
    };
    let image = user(vec![file(Some(33), Some(32))]);
    assert_eq!(estimate_media_bytes(&image), 2 * 4);
    assert_eq!(media_tokens(&image), 0);
    assert!(!requires_media_boundary(&image));
    assert_eq!(
        estimate_media_bytes(&user(vec![file(Some(0), None)])),
        40_000
    );
    assert_eq!(patches(usize::MAX, usize::MAX), 10_000);
    let mut inline = MediaPart::image("https://example.com/picture");
    if let MediaPart::Image { detail, .. } = &mut inline {
        *detail = Some("original".into());
    }
    assert_eq!(estimate_media_bytes(&user(vec![inline])), 7_373);
}

#[test]
fn truncation_preserves_suffix_and_aligned_transcripts() {
    let message = user(vec![upload("old", 100), upload("new", 100)]);
    let suffix = truncate_message(message, 1).unwrap();
    assert_eq!(suffix.media, [upload("new", 100)]);
    assert!(suffix.context.incomplete);

    let message = user(vec![
        MediaPart::text("before"),
        MediaPart::text("<audio>"),
        upload("new", 100),
        MediaPart::text("</audio>"),
        MediaPart::text("after"),
    ]);
    assert!(requires_media_boundary(&message));
    let kept = truncate_message(message.clone(), 7).unwrap();
    assert_eq!(kept.media, message.media[1..]);
    let omitted = truncate_message(message, 6).unwrap();
    assert_eq!(omitted.media, [MediaPart::text("after")]);
}

#[test]
fn trim_preserves_newest_occurrence_and_required_suffix() {
    let mut old = Message::user("<audio>");
    old.media = vec![
        upload("first", 1_200_000),
        MediaPart::text("</audio>"),
        MediaPart::text("still here"),
        upload("second", 1_200_000),
    ];
    let mut history = vec![old.clone()];
    assert!(trim_audio(&mut history, usize::MAX));
    assert_eq!(history[0].media, old.media[2..]);
    assert!(history[0].content.is_empty());
    assert!(history[0].context.incomplete);
    let mut tool = Message::tool_result("call", "");
    tool.media.push(MediaPart::audio_file("file"));
    let latest = user(vec![upload("latest", 1_200_000)]);
    let mut input = vec![old, tool.clone(), latest.clone()];
    assert!(trim_audio(&mut input, 1));
    assert_eq!(input[0].media, [MediaPart::text("still here")]);
    assert_eq!(input[1..], [tool, latest]);
    assert!(trim_audio(&mut input, usize::MAX));
    assert_eq!(
        input[1].content,
        "[Audio omitted to fit the combined audio limit.]"
    );
    assert!(input[1].media.is_empty());
}

#[test]
fn aggregate_retry_is_bounded_and_never_discards_required_audio() {
    let error = rejection(AudioInputErrorKind::CombinedTooLarge);
    let mut messages = vec![user(vec![upload("a", 1)]); 5];
    let mut retries = 0;
    assert!(!retry_audio(
        &rejection(AudioInputErrorKind::Recording),
        &mut retries,
        &mut messages,
        5
    ));
    assert!(!retry_audio(&error, &mut retries, &mut messages, 0));
    for _ in 0..3 {
        assert!(retry_audio(&error, &mut retries, &mut messages, usize::MAX));
    }
    assert_eq!(messages.len(), 2);
    assert!(!retry_audio(
        &error,
        &mut retries,
        &mut messages,
        usize::MAX
    ));
    messages.pop();
    retries = 0;
    assert!(!retry_audio(
        &error,
        &mut retries,
        &mut messages,
        usize::MAX
    ));
}

#[test]
fn inline_repair_removes_only_the_unsampled_submission_and_its_labels() {
    let bad = rejection(AudioInputErrorKind::Recording);
    let mut recording = Message::user("<audio>");
    recording.media = vec![
        wav_clip(&wav_bytes(8000, 80)),
        MediaPart::text("</audio>"),
        MediaPart::text("keep"),
    ];
    let mut input = vec![Message::user("before"), recording.clone()];
    assert!(!discard_rejected_inline(&bad, &mut input, 2));
    input.push(recording);
    assert!(!discard_rejected_inline(&bad, &mut input, 1));
    input.pop();
    input.insert(1, user(vec![upload("file", 200)]));
    assert!(!discard_rejected_inline(&bad, &mut input, 1));
    input.remove(1);
    let invalid = user(vec![MediaPart::audio("invalid")]);
    input.push(invalid.clone());
    assert!(discard_rejected_inline(&bad, &mut input, 1));
    assert_eq!(input[0].content, "before");
    assert!(input[1].content.is_empty());
    assert!(input[1].context.incomplete);
    assert_eq!(input[1].media, [MediaPart::text("keep")]);
    assert_eq!(input[2], invalid);
    assert!(!discard_rejected_inline(&bad, &mut input, 1));
}

#[test]
fn duration_rejection_singles_out_one_measured_overlong_clip() {
    let bad = rejection(AudioInputErrorKind::RecordingTooLong);
    // A small synthetic PCM fixture exercises the full duration threshold.
    let long = wav_clip(&wav_bytes(1, 1_201));
    assert!(audio::exceeds_recording_limit(&long));
    let original = user(vec![upload("file", 1_200_000)]);
    let mut input = vec![original.clone(), user(vec![long.clone(), long])];
    assert!(!discard_rejected_inline(&bad, &mut input, 1));
    input[1].media.pop();
    assert!(!discard_rejected_inline(
        &rejection(AudioInputErrorKind::Recording),
        &mut input,
        1,
    ));
    assert!(discard_rejected_inline(&bad, &mut input, 1));
    assert_eq!(input, [original]);
    assert!(!discard_rejected_inline(&bad, &mut input, 0));
}

#[test]
fn upload_repair_requires_unambiguous_submitted_file() {
    let error = ProviderError::Http {
        status: 404,
        body: UNKNOWN_INPUT_FILE.into(),
    };
    let audio = user(vec![upload("a", 100)]);
    let competing = vec![audio.clone(), audio.clone()];
    assert_eq!(rejected_file(&error, &competing, None), None);
    let mut input = vec![audio];
    let id = rejected_file(&error, &input, None).unwrap().to_owned();
    omit_file(&mut input, &id);
    assert!(input.is_empty());
}

#[test]
fn only_a_confirmed_route_can_identify_the_new_recording() {
    use agent_protocol::context::AudioRoute;
    let route = AudioRoute {
        model: "demo".into(),
        scope: "local".into(),
    };
    let mut messages = vec![user(vec![upload("first", 100)])];
    assert!(confirm_files(&mut messages, &route));
    assert!(!confirm_files(&mut messages, &route));
    let mut second = upload("second", 100);
    if let MediaPart::AudioFile { file_id, .. } = &mut second {
        *file_id = "new".into();
    }
    messages.push(user(vec![second]));
    let invalid = rejection(AudioInputErrorKind::Recording);
    let missing = ProviderError::Http {
        status: 404,
        body: UNKNOWN_INPUT_FILE.into(),
    };
    let other = AudioRoute {
        scope: "other".into(),
        ..route.clone()
    };
    assert_eq!(rejected_file(&invalid, &messages, None), None);
    assert_eq!(rejected_file(&invalid, &messages, Some(&other)), None);
    assert_eq!(rejected_file(&missing, &messages, Some(&route)), None);
    assert_eq!(
        rejected_file(&invalid, &messages, Some(&route)),
        Some("new")
    );
    omit_file(&mut messages, "new");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].media, [upload("first", 100)]);
}

#[test]
fn file_and_recording_errors_have_different_competing_sources() {
    let missing = ProviderError::Http {
        status: 404,
        body: UNKNOWN_INPUT_FILE.into(),
    };
    let rejected = rejection(AudioInputErrorKind::Recording);
    // Both sources must reach the request. Two unknown durations would each
    // reserve the maximum and evict the upload before attribution runs.
    let input = vec![user(vec![
        upload("first", 100),
        wav_clip(&wav_bytes(24_000, 240)),
    ])];
    assert!(rejected_file(&rejected, &input, None).is_none());
    assert_eq!(input[0].media.len(), 2);
    assert!(rejected_file(&missing, &input, None).is_some());
    let input = vec![user(vec![
        MediaPart::audio_file("a"),
        MediaPart::ImageFile {
            file_id: "i".into(),
            detail: None,
            width: None,
            height: None,
        },
    ])];
    assert!(rejected_file(&missing, &input, None).is_none());
    assert!(rejected_file(&rejected, &input, None).is_some());
    let mut tool = Message::tool_result("call", "");
    tool.media.push(MediaPart::audio_file("tool"));
    let input = vec![tool];
    assert!(rejected_file(&missing, &input, None).is_none());
    assert!(rejected_file(&rejected, &input, None).is_none());
}

#[test]
fn invalid_inline_audio_does_not_displace_or_implicate_other_recordings() {
    let old = user(vec![upload("old", 1_200_000)]);
    let invalid = user(vec![MediaPart::audio("data:audio/wav;base64,?")]);
    let mut history = vec![old.clone(), invalid.clone()];
    assert!(!trim_audio(&mut history, 1));
    assert!(!retry_audio(
        &rejection(AudioInputErrorKind::CombinedTooLarge),
        &mut 0,
        &mut history,
        1
    ));
    assert_eq!(history, [old, invalid]);
}

#[test]
fn unsupported_modalities_are_projected_without_transcripts() {
    let source = user(vec![MediaPart::image("i"), upload("private", 500)]);
    let mut input = vec![source.clone()];
    project(&mut input, true, true);
    assert_eq!(input.as_slice(), std::slice::from_ref(&source));
    project(&mut input, true, false);
    assert_eq!(input[0].media[0], source.media[0]);
    assert_eq!(
        input[0].media[1],
        MediaPart::text("audio content omitted because you do not support audio input")
    );
    project(&mut input, false, false);
    assert_eq!(
        input[0].media[0],
        MediaPart::text("image content omitted because you do not support image input")
    );
    assert_eq!(source.media[1], upload("private", 500));
}

#[test]
fn duration_budget_rounds_up_and_caps_unusable_metadata() {
    for (ms, tokens) in [(0, 12_000), (1, 1), (100, 1), (101, 2), (u64::MAX, 12_000)] {
        assert_eq!(audio::tokens(&upload("", ms)), tokens);
    }
    assert_eq!(audio::tokens(&MediaPart::audio_file("missing")), 12_000);
    assert_eq!(audio::tokens(&MediaPart::audio("x".repeat(48_100))), 12_000);
}

fn wav_bytes(rate: u32, samples: u32) -> Vec<u8> {
    let bytes = samples * 2;
    let mut wav = Vec::new();
    wav.extend(b"RIFF");
    wav.extend((36 + bytes).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16_u32.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(1_u16.to_le_bytes());
    wav.extend(rate.to_le_bytes());
    wav.extend((2 * rate).to_le_bytes());
    wav.extend(2_u16.to_le_bytes());
    wav.extend(16_u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(bytes.to_le_bytes());
    wav.resize(44 + bytes as usize, 0);
    wav
}

fn wav_clip(data: &[u8]) -> MediaPart {
    MediaPart::audio(format!("data:audio/wav;base64,{}", STANDARD.encode(data)))
}

#[test]
fn wav_budget_uses_decoded_samples_and_rejects_partial_streams() {
    let mut wav = wav_bytes(8000, 801);
    assert_eq!(audio::tokens(&wav_clip(&wav)), 2);
    assert_eq!(audio::pcm_bytes(&wav_clip(&wav)), 4806);
    wav[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    wav[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(audio::pcm_bytes(&wav_clip(&wav)), 4806);
    wav.pop();
    assert_eq!(audio::pcm_bytes(&wav_clip(&wav)), 57_600_000);
}
