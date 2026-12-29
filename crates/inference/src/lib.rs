//! Giao tiếp với engine suy luận.
//!
//! `chat` nói giao thức chat-completions kiểu OpenAI, dùng chung cho mọi adapter về sau.
//! `llama` quản lý vòng đời tiến trình `llama-server` cục bộ.

pub mod chat;
pub mod llama;
