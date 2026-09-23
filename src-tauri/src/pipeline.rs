//! One guarded route from text to audio.
//!
//! Every synthesis goes through [`synthesize_guarded`], so no call can leave
//! its caller waiting for ever. Two things used to allow that: an upstream
//! panic inside a command dropped the reply entirely, and nothing bounded how
//! long a call could run. Preview also skipped segmenting, so a pasted
//! paragraph reached kokoro-en whole and could hit its 509 phoneme crash.

use crate::batch::Cancel;
use crate::engine::{Audio, SynthesisEngine, SynthesisRequest};
use crate::error::EngineError;
use crate::{estimate, segment};
use std::sync::Arc;
use std::time::Duration;

/// Longest preview allowed, in estimated seconds of speech. Past this the
/// wait belongs in a render, which has progress and a stop button.
pub const PREVIEW_MAX_SECS: f32 = 60.0;

/// How long one synthesis call may run before it is treated as stuck.
///
/// This catches hangs, not slowness, so it is deliberately generous: killing a
/// healthy call fails the user's work, while a real hang also has Stop. A
/// 4-core layout was measured at RTF 2.4 on one call (33 s for 14 s of audio),
/// which a 4x margin had already cut off. Ten times the audio, with a two
/// minute floor, leaves room for a busier machine than that.
pub fn timeout_for(text: &str, speed: f32) -> Duration {
    Duration::from_secs_f32((estimate::rough_secs(text, speed) * 10.0).max(120.0))
}

/// Refuse a preview that would keep the user waiting too long.
pub fn check_preview_length(text: &str, voice: &str, speed: f32) -> Result<(), EngineError> {
    let secs = estimate::speech_secs(text, voice, speed);
    if secs > PREVIEW_MAX_SECS {
        return Err(EngineError::PreviewTooLong {
            secs: secs.round() as u32,
        });
    }
    Ok(())
}

/// Run one synthesis in its own task, bounded by `limit`.
///
/// The task turns an upstream panic into [`EngineError::Crashed`] instead of a
/// lost reply.
pub async fn synthesize_guarded<E: SynthesisEngine + 'static>(
    engine: &Arc<E>,
    request: SynthesisRequest,
    limit: Duration,
) -> Result<Audio, EngineError> {
    let owned = Arc::clone(engine);
    let mut task = tokio::spawn(async move { owned.synthesize(&request).await });
    match tokio::time::timeout(limit, &mut task).await {
        Ok(Ok(result)) => result,
        Ok(Err(join)) if join.is_panic() => Err(EngineError::Crashed),
        Ok(Err(join)) => Err(EngineError::SynthesisFailed(join.to_string())),
        Err(_) => {
            // Abort frees an async wait but cannot interrupt inference already
            // running on a thread. That engine stays busy until it returns,
            // which is why the error offers a restart.
            task.abort();
            Err(EngineError::TimedOut {
                secs: limit.as_secs(),
            })
        }
    }
}

/// Speak a piece of text on one engine: segment, synthesise each piece under
/// its own time limit, then join. `timeout` is a parameter so tests can use
/// short limits.
pub async fn speak<E: SynthesisEngine + 'static>(
    engine: &Arc<E>,
    text: &str,
    voice: &str,
    speed: f32,
    cancel: &Cancel,
    timeout: impl Fn(&str) -> Duration,
) -> Result<Audio, EngineError> {
    let pieces = segment::segments(text);
    if pieces.is_empty() {
        return Err(EngineError::EmptyOutput);
    }
    let mut samples = Vec::new();
    for piece in pieces {
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let limit = timeout(&piece);
        let request = SynthesisRequest::new(piece, voice).with_speed(speed);
        let audio = synthesize_guarded(engine, request, limit).await?;
        samples.extend_from_slice(&audio.samples);
    }
    Ok(Audio { samples })
}
