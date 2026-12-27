pub mod bgm_library;
pub mod dsp;
pub mod mixer;
pub mod music;
pub mod synth;
pub mod tts;

pub use bgm_library::{
    is_builtin_bgm, list_bgm_catalog, loop_pcm_with_crossfade, resolve_external_bgm_file,
    synth_builtin_bgm, BgmCatalogEntry,
};
pub use dsp::apply_audio_fx_chain;
pub use mixer::{
    inspect_wav_file, mix_audio_score, mix_timeline_audio, write_wav_stereo_i16, AudioInspectReport,
};
pub use music::synth_music_score;
pub use synth::{synth_bed, synth_preset, synth_tone};
pub use tts::{prepare_timeline_audio, PreparedAudioReport, TtsAssetSummary};
