//! Project typed attachments onto each provider's content format. Never serialize
//! local retention flags, file metadata or a transcript alongside the recording.

use agent_protocol::{MediaPart, Message, Role};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::borrow::Cow;

const MAX_AUDIO_BYTES: usize = 50 * 1024 * 1024;
const INVALID: &str = "audio content omitted because it could not be processed";
const TOO_LARGE: &str =
    "audio content omitted because it exceeded the supported size limit; use a smaller audio file";
const UNSUPPORTED: &str =
    "audio content omitted because its format is not supported; use wav, mp3, m4a, webm, or ogg";

fn data_url(url: &str) -> Option<(&str, &str)> {
    let (header, payload) = url.split_once(',')?;
    if !header.get(..5)?.eq_ignore_ascii_case("data:") || payload.is_empty() {
        return None;
    }
    let mut parts = header.get(5..)?.split(';');
    let mime = parts.next().filter(|s| !s.is_empty())?;
    parts
        .any(|p| p.eq_ignore_ascii_case("base64"))
        .then_some((mime, payload))
}

/// Validate and canonicalize the same bytes used to estimate decoded duration.
/// Errors are stable replacement text for a malformed or unsupported inline clip.
pub fn decode_audio(url: &str) -> Result<(&'static str, Vec<u8>), &'static str> {
    let (mime, payload) = data_url(url).ok_or(INVALID)?;
    let canonical = match mime.to_ascii_lowercase().as_str() {
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => "audio/wav",
        "audio/mp3" | "audio/mpeg" => "audio/mpeg",
        "audio/mp4" | "audio/m4a" | "audio/x-m4a" => "audio/mp4",
        "audio/webm" => "audio/webm",
        "audio/ogg" => "audio/ogg",
        _ => return Err(UNSUPPORTED),
    };
    if payload.len() > MAX_AUDIO_BYTES.div_ceil(3) * 4 {
        return Err(TOO_LARGE);
    }
    let bytes = STANDARD.decode(payload).map_err(|_| INVALID)?;
    if bytes.len() > MAX_AUDIO_BYTES {
        return Err(TOO_LARGE);
    }
    Ok((canonical, bytes))
}

/// Protocols without named standalone outputs must not fabricate a tool
/// call ID. Keep the host's name and payload together as ordinary input.
pub(crate) fn input_role(message: &Message) -> Role {
    if message.is_standalone_tool_output() {
        Role::User
    } else {
        message.role
    }
}

pub(crate) fn input_text(message: &Message) -> Cow<'_, str> {
    if message.is_standalone_tool_output() {
        Cow::Owned(json!({"tool":message.context.key,"output":message.content}).to_string())
    } else {
        Cow::Borrowed(&message.content)
    }
}

fn fallback(part: &MediaPart) -> &str {
    match part {
        MediaPart::Text { text } => text,
        MediaPart::Audio { .. } | MediaPart::AudioFile { .. } => {
            "audio content omitted because you do not support audio input"
        }
        _ => "image content omitted because you do not support image input",
    }
}

pub(crate) fn text_only(message: &Message) -> Cow<'_, str> {
    let mut text = input_text(message);
    for part in &message.media {
        if !text.is_empty() {
            text.to_mut().push('\n');
        }
        text.to_mut().push_str(fallback(part));
    }
    text
}

fn blocks(
    text: &str,
    media: &[MediaPart],
    text_type: &str,
    project: impl Fn(&MediaPart) -> Value,
) -> Value {
    if media.is_empty() {
        return Value::String(text.to_owned());
    }
    let mut parts = Vec::with_capacity(media.len() + 1);
    if !text.is_empty() {
        parts.push(json!({"type":text_type, "text":text}));
    }
    parts.extend(media.iter().map(project));
    Value::Array(parts)
}

pub(crate) fn responses_content(message: &Message) -> Value {
    blocks(
        &message.content,
        &message.media,
        "input_text",
        |part| match part {
            MediaPart::Text { text } => json!({"type":"input_text","text":text}),
            MediaPart::Image { detail, .. } | MediaPart::ImageFile { detail, .. } => {
                let mut image = match part {
                    MediaPart::Image { image_url, .. } => {
                        json!({"type":"input_image","image_url":image_url})
                    }
                    MediaPart::ImageFile { file_id, .. } => {
                        json!({"type":"input_image","file_id":file_id})
                    }
                    _ => unreachable!(),
                };
                if let Some(detail) = detail {
                    image["detail"] = json!(detail);
                }
                image
            }
            MediaPart::AudioFile { file_id, .. } => json!({"type":"input_audio","file_id":file_id}),
            MediaPart::Audio { audio_url, .. } => match decode_audio(audio_url) {
                Ok((mime, _)) => {
                    let payload = audio_url.split_once(',').unwrap().1;
                    json!({"type":"input_audio","audio_url":format!("data:{mime};base64,{payload}")})
                }
                Err(text) => json!({"type":"input_text","text":text}),
            },
        },
    )
}

pub(crate) fn chat_content(message: &Message) -> Value {
    if input_role(message) != Role::User {
        // Chat Completions only accepts text on tool result messages.
        return Value::String(text_only(message).into_owned());
    }
    blocks(&input_text(message), &message.media, "text", |part| {
        match part {
            MediaPart::Image {
                image_url, detail, ..
            } => {
                let mut image = json!({"url":image_url});
                if let Some(detail) = detail {
                    image["detail"] = json!(detail);
                }
                return json!({"type":"image_url","image_url":image});
            }
            MediaPart::Audio { audio_url, .. } => {
                if let Ok((mime @ ("audio/wav" | "audio/mpeg"), _)) = decode_audio(audio_url) {
                    let data = audio_url.split_once(',').unwrap().1;
                    let format = if mime == "audio/wav" { "wav" } else { "mp3" };
                    return json!({"type":"input_audio","input_audio":{"format":format,"data":data}});
                }
            }
            _ => {}
        }
        json!({"type":"text","text":fallback(part)})
    })
}

pub(crate) fn claude_content(message: &Message) -> Value {
    blocks(
        &input_text(message),
        &message.media,
        "text",
        |part| match part {
            MediaPart::Image { image_url, .. } => {
                let source = match data_url(image_url) {
                    Some((mime, data)) => json!({"type":"base64","media_type":mime,"data":data}),
                    None => json!({"type":"url","url":image_url}),
                };
                json!({"type":"image","source":source})
            }
            MediaPart::ImageFile { file_id, .. } => {
                json!({"type":"image","source":{"type":"file","file_id":file_id}})
            }
            _ => json!({"type":"text","text":fallback(part)}),
        },
    )
}

pub(crate) fn gemini_part(part: &MediaPart) -> Value {
    let url = match part {
        MediaPart::Text { text } => return json!({"text":text}),
        MediaPart::Image { image_url, .. } => image_url,
        MediaPart::Audio { audio_url, .. } => audio_url,
        MediaPart::ImageFile { file_id, .. } | MediaPart::AudioFile { file_id, .. } => file_id,
    };
    match data_url(url) {
        Some((mime, data)) => json!({"inlineData":{"mimeType":mime,"data":data}}),
        None => json!({"fileData":{"fileUri":url}}),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        claude, gemini,
        openai::{chat, responses},
    };

    fn mixed() -> Message {
        let mut message = Message::user("describe");
        message.media = vec![
            MediaPart::image("data:image/png;base64,YQ=="),
            MediaPart::Audio {
                audio_url: "data:audio/x-wav;base64,Yg==".into(),
                duration_ms: Some(324),
                transcript: Some("sound".into()),
            },
        ];
        message.context.retain_across_windows = Some(true);
        message
    }

    #[test]
    fn responses_preserves_order_and_references_without_local_metadata() {
        let mut message = mixed();
        message.media.extend([
            MediaPart::ImageFile {
                file_id: "file-i".into(),
                detail: Some("original".into()),
                width: Some(123),
                height: Some(456),
            },
            MediaPart::audio_file("file-a"),
            MediaPart::audio("data:audio/wav;base64,!?"),
        ]);
        let mut tool = Message::tool_result("call", "describe");
        tool.media = message.media.clone();
        let body = responses::build_body("m", &[message, tool], None, None, false);
        let parts = &body["input"][0]["content"];
        assert_eq!(
            parts,
            &json!([
                {"type":"input_text","text":"describe"},
                {"type":"input_image","image_url":"data:image/png;base64,YQ=="},
                {"type":"input_audio","audio_url":"data:audio/wav;base64,Yg=="},
                {"type":"input_image","file_id":"file-i","detail":"original"},
                {"type":"input_audio","file_id":"file-a"},
                {"type":"input_text","text":INVALID}
            ])
        );
        assert_eq!(parts, &body["input"][1]["output"]);
        assert!(!body.to_string().contains("retain_across_windows"));
    }

    #[test]
    fn provider_specific_wire_shapes_and_audio_fallback() {
        let messages = [mixed()];
        let chat = chat::build_body("m", &messages, None, None, false);
        let parts = &chat["messages"][0]["content"];
        assert_eq!(parts[1]["image_url"]["url"], "data:image/png;base64,YQ==");
        assert_eq!(
            parts[2]["input_audio"],
            json!({"format":"wav","data":"Yg=="})
        );
        let claude = claude::build_body("m", &messages, None, None, false);
        let parts = &claude["messages"][0]["content"];
        assert_eq!(parts[1]["source"]["media_type"], "image/png");
        assert_eq!(
            parts[2]["text"],
            "audio content omitted because you do not support audio input"
        );
        assert!(!claude.to_string().contains("sound"));
        let gemini = gemini::build_body(&messages, None, None);
        let parts = &gemini["contents"][0]["parts"];
        assert_eq!(parts[1]["inlineData"]["data"], "YQ==");
        assert_eq!(parts[2]["inlineData"]["data"], "Yg==");
    }

    #[test]
    fn standalone_context_stays_separate_from_real_tool_results() {
        let mut output = Message::tool_result("call", "result");
        output.media = vec![
            MediaPart::text("caption"),
            MediaPart::image("data:image/png;base64,YQ=="),
        ];
        let mut context = Message::standalone_tool_output("workspace", "state");
        context.media = mixed().media;
        let messages = [output, context];
        let expected = json!({"tool":"workspace","output":"state"}).to_string();
        let chat = chat::build_body("m", &messages, None, None, false);
        assert_eq!(chat["messages"][0]["tool_call_id"], "call");
        assert_eq!(chat["messages"][1]["role"], "user");
        assert_eq!(chat["messages"][1]["content"][0]["text"], expected);
        assert_eq!(chat["messages"][1]["content"][1]["type"], "image_url");
        let claude = claude::build_body("m", &messages, None, None, false);
        assert_eq!(claude["messages"][0]["content"][0]["tool_use_id"], "call");
        assert_eq!(claude["messages"][1]["content"][0]["text"], expected);
        assert_eq!(claude["messages"][1]["content"][1]["type"], "image");
        let gemini = gemini::build_body(&messages, None, None);
        let parts = &gemini["contents"][0]["parts"];
        assert_eq!(
            parts[0]["functionResponse"]["response"]["content"],
            "result\ncaption"
        );
        assert_eq!(
            parts[0]["functionResponse"]["parts"],
            json!([
                {"inlineData":{"mimeType":"image/png","data":"YQ=="}}
            ])
        );
        assert_eq!(parts[1]["text"], expected);
        assert_eq!(parts[2]["inlineData"]["mimeType"], "image/png");
        let responses = responses::build_body("m", &messages, None, None, false);
        assert_eq!(responses["input"][1]["name"], "workspace");
        assert_eq!(responses["input"][1]["output"][0]["text"], "state");
        for body in [chat, claude, gemini, responses] {
            assert!(!body.to_string().contains("sound"));
        }
    }

    #[test]
    fn unsupported_uploads_do_not_send_local_transcripts_as_text() {
        let mut message = Message::user("");
        message.media = vec![MediaPart::AudioFile {
            file_id: "file-a".into(),
            duration_ms: Some(450),
            transcript: Some("local transcript".into()),
        }];
        let messages = [message];
        for body in [
            chat::build_body("m", &messages, None, None, false),
            claude::build_body("m", &messages, None, None, false),
        ] {
            let text = &body["messages"][0]["content"][0]["text"];
            assert_eq!(
                text,
                "audio content omitted because you do not support audio input"
            );
            assert!(!body.to_string().contains("local transcript"));
        }
    }
}
