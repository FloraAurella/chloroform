pub mod compiler;
pub mod schema;
pub mod templates;

pub use compiler::{
    compile_analog_script, compile_analog_script_with_context,
    compile_analog_script_with_search_dirs, CompileContext,
};
pub use schema::*;
pub use templates::{
    builtin_templates, discover_all_templates, list_channels, parse_hex_color, resolve_template,
    save_custom_template, ChannelInfo, ChannelTemplate, DisclaimerOverlay, FrameStyle,
    StationBugOverlay, TemplatePalette, TickerOverlay,
};
