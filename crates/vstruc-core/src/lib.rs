pub mod ir;
pub mod resolver;
pub mod validator;

pub use ir::*;
pub use resolver::{resolve_timeline, ResolvedAudioEvent, ResolvedClip, ResolvedTimeline};
pub use validator::{validate_timeline, Diagnostic, DiagnosticSeverity, ValidationReport};
