//! OpenAI Responses API 协议（`POST /responses`）。

mod decoder;
mod event;
mod request;
mod types;

pub use decoder::decode;
pub use event::ResponseStreamEvent;
pub use request::build_body;
