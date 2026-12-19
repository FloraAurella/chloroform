pub mod ir;
pub mod resolver;
pub mod validator;

pub use ir::*;
pub use resolver::{
    audit_audio_timeline, resolve_timeline, AudioOverlapIssue, AudioTimelineAudit,
    ResolvedAudioEvent, ResolvedClip, ResolvedTimeline,
};
pub use validator::{validate_timeline, Diagnostic, DiagnosticSeverity, ValidationReport};
