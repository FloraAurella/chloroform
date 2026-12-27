pub mod ai_skins;
pub mod compiler;
pub mod events;
pub mod extra_apps;
pub mod icons;
pub mod ime_dict;
pub mod macos;
pub mod markdown;
pub mod schema;
pub mod state;
pub mod tokenizer;
pub mod wallpaper;
pub mod web_ui;
pub mod widgets;
mod xp;

pub use compiler::{compile_screenlife_script_with_context, ScreenlifeCompileContext};
pub use events::{AiEventPayload, AiToolEventKind, ImeMode};
pub use schema::*;
