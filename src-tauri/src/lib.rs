//! TextAudible backend.
//!
//! Offline text-to-speech. The application makes no outbound network connection
//! (C1) and writes user text only to files the user explicitly asked for (C5).

pub mod audio;
pub mod engine;
pub mod error;
pub mod guards;
