//! Dual-track Instrumental BGM Library:
//! 1. 16 curated multi-track procedural pure-instrumental compositions (zero copyright, loopable).
//! 2. Same-permission external drop-in `.mp3`/`.wav`/`.flac`/`.ogg`/`.m4a` discovery from
//!    `<project>/assets_lib/bgm/`, `.vstruc/assets/bgm/`, and `~/.vstruc/assets/bgm/`.

use crate::music::synth_music_score;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use vstruc_core::{
    normalize_asset_id, AssetKind, AssetLibraryResolver, AssetScope, MusicInstrument,
    MusicScoreSpec, NoteEvent,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BgmCatalogEntry {
    pub id: String,
    pub title: String,
    pub mood: String,
    pub bpm: f32,
    pub description: String,
    pub scope: AssetScope,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_path: Option<PathBuf>,
}

struct BuiltinBgmDef {
    id: &'static str,
    title: &'static str,
    mood: &'static str,
    bpm: f32,
    description: &'static str,
    layers: &'static [(MusicInstrument, f32, f32, f32, &'static [&'static str])],
    // (instrument, gain, detune_cents, reverb, notes)
}

const BUILTIN_BGMS: &[BuiltinBgmDef] = &[
    // --- 悬疑 / 调查 / Screenlife (5 tracks) ---
    BuiltinBgmDef {
        id: "midnight_investigation",
        title: "深夜调查 (Midnight Investigation)",
        mood: "suspense",
        bpm: 86.0,
        description: "毛毡钢琴与低沉弦乐铺底，适合 2008 桌面调查与 AI 推演。",
        layers: &[
            (
                MusicInstrument::WarmPiano,
                0.56,
                0.0,
                0.36,
                &[
                    "D4:1", "F4:1", "A4:1", "G4:1", "F4:1", "E4:1", "D4:2", "C4:1", "E4:1", "G4:1",
                    "A4:1", "G4:1", "F4:1", "E4:2",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.34,
                0.0,
                0.44,
                &["D3+A3:4", "Bb2+F3:4", "C3+G3:4", "A2+E3:4"],
            ),
            (
                MusicInstrument::SubBass,
                0.24,
                0.0,
                0.12,
                &["D2:4", "Bb1:4", "C2:4", "A1:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "cold_case_piano",
        title: "悬案独奏 (Cold Case Piano)",
        mood: "suspense",
        bpm: 74.0,
        description: "极简小调原声钢琴独奏配轻柔长弦，克制而有叙事张力。",
        layers: &[
            (
                MusicInstrument::WarmPiano,
                0.64,
                0.0,
                0.42,
                &[
                    "A4:1.5", "E4:0.5", "F4:1", "E4:1", "D4:1.5", "C4:0.5", "B3:2", "C4:1.5",
                    "E4:0.5", "G4:1", "F4:1", "E4:2", "R:2",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.28,
                0.0,
                0.48,
                &["A2+E3:4", "D3+A3:4", "F2+C3:4", "E2+B2:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "digital_pulse_suspense",
        title: "数据追踪 (Digital Pulse)",
        mood: "suspense",
        bpm: 108.0,
        description: "精密节奏低音与合成琶音，适合 AI 工具调用、检索与路径推理。",
        layers: &[
            (
                MusicInstrument::FmEpiano,
                0.44,
                0.0,
                0.24,
                &[
                    "E4:0.5", "G4:0.5", "B4:0.5", "G4:0.5", "E4:0.5", "G4:0.5", "D5:0.5", "B4:0.5",
                    "C4:0.5", "E4:0.5", "G4:0.5", "E4:0.5", "B3:0.5", "D4:0.5", "F#4:0.5",
                    "D4:0.5",
                ],
            ),
            (
                MusicInstrument::SubBass,
                0.34,
                0.0,
                0.08,
                &["E2:2", "E2:2", "C2:2", "B1:2"],
            ),
            (
                MusicInstrument::LofiDrum,
                0.22,
                0.0,
                0.10,
                &[
                    "C2:1", "F#2:0.5", "F#2:0.5", "D2:1", "F#2:1", "C2:1", "F#2:0.5", "C2:0.5",
                    "D2:1", "F#2:1",
                ],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "rainy_desk_noir",
        title: "雨夜书桌 (Rainy Desk Noir)",
        mood: "suspense",
        bpm: 78.0,
        description: "黑色电影质感暖电钢七和弦配柔低音，深夜屏幕独白绝配。",
        layers: &[
            (
                MusicInstrument::FmEpiano,
                0.50,
                -4.0,
                0.40,
                &[
                    "D3+F3+A3+C4:4",
                    "G3+Bb3+D4+F4:4",
                    "C3+E3+G3+Bb3:4",
                    "A2+C#3+E3+G3:4",
                ],
            ),
            (
                MusicInstrument::WarmPiano,
                0.36,
                0.0,
                0.42,
                &[
                    "R:1", "A4:1", "G4:1", "F4:1", "R:1", "D4:1", "F4:1", "E4:1", "R:1", "G4:1",
                    "E4:1", "D4:1", "C#4:2", "R:2",
                ],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "ticking_deadline",
        title: "倒计时迫近 (Ticking Deadline)",
        mood: "suspense",
        bpm: 118.0,
        description: "紧凑低音推进与高张力弦乐，适合高潮拦截与紧急时刻。",
        layers: &[
            (
                MusicInstrument::SubBass,
                0.42,
                0.0,
                0.10,
                &[
                    "C2:0.5", "C2:0.5", "R:0.5", "C2:0.5", "G1:0.5", "G1:0.5", "R:0.5", "G1:0.5",
                    "Ab1:0.5", "Ab1:0.5", "R:0.5", "Ab1:0.5", "G1:0.5", "G1:0.5", "B1:1",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.40,
                0.0,
                0.36,
                &["C3+G3+Eb4:4", "Ab2+Eb3+C4:4"],
            ),
            (
                MusicInstrument::LofiDrum,
                0.24,
                0.0,
                0.08,
                &[
                    "C2:0.5", "F#2:0.5", "C2:0.5", "F#2:0.5", "D2:0.5", "F#2:0.5", "C2:0.5",
                    "F#2:0.5", "C2:0.5", "F#2:0.5", "C2:0.5", "F#2:0.5", "D2:0.5", "F#2:0.5",
                    "D2:0.5", "F#2:0.5",
                ],
            ),
        ],
    },
    // --- 怀旧 / 90s–2008 氛围 (4 tracks) ---
    BuiltinBgmDef {
        id: "summer_2008_nostalgia",
        title: "2008 盛夏回忆 (Summer 2008)",
        mood: "nostalgia",
        bpm: 92.0,
        description: "明亮温暖的原声钢琴与尼龙吉他，还原千禧年代清新回忆感。",
        layers: &[
            (
                MusicInstrument::NylonGuitar,
                0.54,
                0.0,
                0.30,
                &[
                    "G3:0.5", "B3:0.5", "D4:0.5", "G4:0.5", "D4:0.5", "B3:0.5", "G3:1", "E3:0.5",
                    "G3:0.5", "B3:0.5", "E4:0.5", "B3:0.5", "G3:0.5", "E3:1", "C3:0.5", "E3:0.5",
                    "G3:0.5", "C4:0.5", "G3:0.5", "E3:0.5", "C3:1", "D3:0.5", "F#3:0.5", "A3:0.5",
                    "D4:0.5", "A3:0.5", "F#3:0.5", "D3:1",
                ],
            ),
            (
                MusicInstrument::WarmPiano,
                0.42,
                0.0,
                0.36,
                &[
                    "B4:1.5", "A4:0.5", "G4:2", "G4:1.5", "F#4:0.5", "E4:2", "E4:1", "G4:1",
                    "B4:1", "A4:1", "A4:2", "R:2",
                ],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "county_tv_evening",
        title: "县城晚间频道 (County TV Evening)",
        mood: "nostalgia",
        bpm: 100.0,
        description: "五声调式古筝拨弦配 90 年代电钢铺底，中式复古电视台专用。",
        layers: &[
            (
                MusicInstrument::GuzhengPluck,
                0.56,
                -8.0,
                0.32,
                &[
                    "E4:1", "G4:0.5", "A4:0.5", "B4:1", "A4:0.5", "G4:0.5", "E4:2", "D4:2", "E4:1",
                    "G4:0.5", "A4:0.5", "D5:1", "B4:0.5", "A4:0.5", "G4:2", "E4:2",
                ],
            ),
            (
                MusicInstrument::FmEpiano,
                0.32,
                -8.0,
                0.34,
                &["E3+G3+B3:4", "D3+G3+A3:4", "C3+E3+G3:4", "E3+B3:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "old_photo_waltz",
        title: "旧相册圆舞曲 (Old Photo Waltz)",
        mood: "nostalgia",
        bpm: 96.0,
        description: "温柔三拍子钢琴华尔兹配柔弦，适合翻看旧照片与书信桥段。",
        layers: &[
            (
                MusicInstrument::WarmPiano,
                0.58,
                -5.0,
                0.40,
                &[
                    "E4:2", "G4:1", "F#4:2", "D4:1", "E4:2", "B3:1", "C4:3", "D4:2", "E4:1",
                    "F#4:2", "G4:1", "E4:3", "R:3",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.32,
                0.0,
                0.44,
                &[
                    "E3+B3:3", "D3+A3:3", "C3+G3:3", "B2+F#3:3", "A2+E3:3", "D3+A3:3", "E3+B3:6",
                ],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "midnight_radio_lofi",
        title: "深夜电台 Lo-Fi (Midnight Radio)",
        mood: "nostalgia",
        bpm: 82.0,
        description: "慵懒 Lo-Fi 电钢九和弦配轻柔鼓点，适合编程、工作与日常 AI 对话。",
        layers: &[
            (
                MusicInstrument::FmEpiano,
                0.50,
                -6.0,
                0.32,
                &[
                    "F3+A3+C4+E4:4",
                    "E3+G3+B3+D4:4",
                    "D3+F3+A3+C4:4",
                    "C3+E3+G3+B3:4",
                ],
            ),
            (
                MusicInstrument::LofiDrum,
                0.24,
                0.0,
                0.12,
                &[
                    "C2:1", "F#2:1", "D2:1", "F#2:1", "C2:1", "F#2:0.5", "C2:0.5", "D2:1", "F#2:1",
                    "C2:1", "F#2:1", "D2:1", "F#2:1", "C2:1", "F#2:1", "D2:1", "F#2:1",
                ],
            ),
        ],
    },
    // --- 治愈 / 日常 / 抒情 (4 tracks) ---
    BuiltinBgmDef {
        id: "quiet_morning_piano",
        title: "静谧晨光钢琴 (Quiet Morning Piano)",
        mood: "calm",
        bpm: 76.0,
        description: "清澈舒缓的 C 大调原声毛毡钢琴纯音乐，日常科普与温馨旁白百搭。",
        layers: &[
            (
                MusicInstrument::WarmPiano,
                0.62,
                0.0,
                0.38,
                &[
                    "C4:1", "E4:1", "G4:1", "C5:1", "B4:1", "G4:1", "A4:2", "F4:1", "A4:1", "C5:1",
                    "A4:1", "G4:2", "E4:2",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.26,
                0.0,
                0.44,
                &["C3+G3:4", "A2+E3:4", "F2+C3:4", "G2+D3:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "warm_tea_guitar",
        title: "午后暖茶吉他 (Warm Tea Guitar)",
        mood: "calm",
        bpm: 88.0,
        description: "轻松干净的尼龙木吉他分解和弦，适合教程展示与轻松对话。",
        layers: &[(
            MusicInstrument::NylonGuitar,
            0.60,
            0.0,
            0.28,
            &[
                "C3:0.5", "G3:0.5", "C4:0.5", "E4:0.5", "G4:1", "E4:1", "A2:0.5", "E3:0.5",
                "A3:0.5", "C4:0.5", "E4:1", "C4:1", "F2:0.5", "C3:0.5", "F3:0.5", "A3:0.5", "C4:1",
                "A3:1", "G2:0.5", "D3:0.5", "G3:0.5", "B3:0.5", "D4:1", "B3:1",
            ],
        )],
    },
    BuiltinBgmDef {
        id: "starlight_musicbox",
        title: "星光八音盒 (Starlight Musicbox)",
        mood: "calm",
        bpm: 80.0,
        description: "清脆纯净八音盒主旋律配轻柔长弦，梦幻而治愈。",
        layers: &[
            (
                MusicInstrument::MusicBox,
                0.56,
                0.0,
                0.44,
                &[
                    "G5:1", "E5:1", "C5:1", "E5:1", "F5:1", "D5:1", "B4:2", "C5:1", "E5:1", "G5:1",
                    "A5:1", "G5:2", "R:2",
                ],
            ),
            (
                MusicInstrument::SoftStrings,
                0.26,
                0.0,
                0.48,
                &["C3+G3:4", "G2+D3:4", "A2+E3:4", "C3+G3:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "gentle_horizon_strings",
        title: "地平线柔弦 (Gentle Horizon)",
        mood: "calm",
        bpm: 68.0,
        description: "电影感宽广多声部弦乐铺底配高音钢琴点缀，适合结尾升华。",
        layers: &[
            (
                MusicInstrument::SoftStrings,
                0.52,
                0.0,
                0.52,
                &["F3+A3+C4:4", "G3+B3+D4:4", "E3+G3+B3:4", "A2+E3+A3:4"],
            ),
            (
                MusicInstrument::WarmPiano,
                0.36,
                0.0,
                0.46,
                &["C5:2", "A4:2", "B4:2", "D5:2", "E5:2", "B4:2", "C5:4"],
            ),
        ],
    },
    // --- 恐怖 / 规则怪谈 (3 tracks) ---
    BuiltinBgmDef {
        id: "corridor_dread_ambient",
        title: "长廊压迫 (Corridor Dread)",
        mood: "horror",
        bpm: 60.0,
        description: "低频暗黑氛围铺底与稀疏钟鸣，适合模拟恐怖与夜间监控。",
        layers: &[
            (
                MusicInstrument::DarkPad,
                0.54,
                -14.0,
                0.55,
                &["C2+Eb2+Gb2:4", "B1+D2+F2:4", "C2+Gb2:4", "A1+Eb2:4"],
            ),
            (
                MusicInstrument::Bell,
                0.26,
                -18.0,
                0.62,
                &["R:3", "Eb5:1", "R:7", "C5:1", "R:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "broken_lullaby_minor",
        title: "走音小调摇篮曲 (Broken Lullaby)",
        mood: "horror",
        bpm: 70.0,
        description: "微走音八音盒配深沉钢琴低音，规则怪谈与诡异反差专用。",
        layers: &[
            (
                MusicInstrument::MusicBox,
                0.50,
                -20.0,
                0.50,
                &[
                    "E5:1", "G5:1", "F#5:1", "E5:1", "B4:2", "R:2", "E5:1", "G5:1", "A5:1",
                    "F#5:1", "E5:2", "R:2",
                ],
            ),
            (
                MusicInstrument::DetunedPiano,
                0.34,
                -16.0,
                0.46,
                &["E2:4", "B1:4", "C2:4", "B1:4"],
            ),
        ],
    },
    BuiltinBgmDef {
        id: "static_abyss_drone",
        title: "静默深渊 (Static Abyss)",
        mood: "horror",
        bpm: 56.0,
        description: "深层低频共鸣与极简暗弦，零旋律干扰旁白，制造窒息空间感。",
        layers: &[
            (
                MusicInstrument::SubBass,
                0.44,
                -10.0,
                0.40,
                &["D1:8", "Db1:8"],
            ),
            (
                MusicInstrument::DarkPad,
                0.42,
                -12.0,
                0.58,
                &["D2+A2:8", "Db2+Ab2:8"],
            ),
        ],
    },
];

/// List all available BGM tracks (project/workspace/global drop-in audio files + 16 built-in presets).
pub fn list_bgm_catalog(
    project_dir: Option<&Path>,
    mood_filter: Option<&str>,
) -> Vec<BgmCatalogEntry> {
    let mut entries = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mood_norm = mood_filter.map(|m| m.trim().to_ascii_lowercase());

    // 1. Discover external drop-in BGM files first (same-permission override!)
    let resolver = AssetLibraryResolver::for_project(project_dir, None);
    for asset in resolver.list(Some(AssetKind::Bgm)) {
        if mood_norm
            .as_deref()
            .is_some_and(|m| m != "custom" && m != "all")
        {
            continue;
        }
        let id = normalize_asset_id(&asset.id);
        if seen.insert(id.clone()) {
            entries.push(BgmCatalogEntry {
                id,
                title: asset
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| asset.id.clone()),
                mood: "custom".into(),
                bpm: 0.0,
                description: asset
                    .description
                    .unwrap_or_else(|| "外部曲库纯音乐文件".into()),
                scope: asset.scope,
                file_path: asset.path,
            });
        }
    }

    // 2. Append 16 built-in curated procedural pure-instrumental presets
    for def in BUILTIN_BGMS {
        if let Some(mf) = &mood_norm {
            if mf != "all" && def.mood != mf.as_str() {
                continue;
            }
        }
        if seen.insert(def.id.to_string()) {
            entries.push(BgmCatalogEntry {
                id: def.id.to_string(),
                title: def.title.to_string(),
                mood: def.mood.to_string(),
                bpm: def.bpm,
                description: def.description.to_string(),
                scope: AssetScope::Builtin,
                file_path: None,
            });
        }
    }

    entries
}

/// Resolve an external drop-in BGM audio file from project/workspace/global `bgm/` libraries.
pub fn resolve_external_bgm_file(name: &str, project_dir: Option<&Path>) -> Option<PathBuf> {
    let resolver = AssetLibraryResolver::for_project(project_dir, None);
    resolver.resolve(AssetKind::Bgm, name).and_then(|a| a.path)
}

/// Returns true if `name` matches one of the 16 built-in curated instrumental BGM tracks.
pub fn is_builtin_bgm(name: &str) -> bool {
    let norm = normalize_asset_id(name);
    BUILTIN_BGMS.iter().any(|b| b.id == norm)
}

/// Synthesize a built-in curated multi-track instrumental BGM preset to exact stereo 48kHz PCM.
pub fn synth_builtin_bgm(
    name: &str,
    target_sec: f32,
    sample_rate: u32,
    seed: u64,
) -> Option<Vec<f32>> {
    let norm = normalize_asset_id(name);
    let def = BUILTIN_BGMS.iter().find(|b| b.id == norm)?;
    let dur = target_sec.max(0.5);
    let total_frames = ((dur * sample_rate as f32).ceil() as usize).max(1);
    let mut mix = vec![0.0f32; total_frames * 2];

    for (li, &(instrument, gain, detune_cents, reverb, notes)) in def.layers.iter().enumerate() {
        let score = MusicScoreSpec {
            bpm: def.bpm,
            instrument,
            notes: notes
                .iter()
                .map(|s| NoteEvent::Shorthand((*s).into()))
                .collect(),
            detune_cents,
            wow_flutter: if def.mood == "horror" {
                0.14
            } else if def.mood == "nostalgia" {
                0.06
            } else {
                0.0
            },
            reverb,
            repeat: 0,
            loop_to_sec: Some(dur),
            tail_sec: 0.4,
        };
        let layer_pcm = synth_music_score(
            &score,
            sample_rate,
            seed ^ (li as u64 + 1).wrapping_mul(0x517C_C1B7),
        );
        let n = (layer_pcm.len() / 2).min(total_frames);
        for i in 0..n {
            mix[i * 2] += layer_pcm[i * 2] * gain;
            mix[i * 2 + 1] += layer_pcm[i * 2 + 1] * gain;
        }
    }

    // Smooth musical loudness normalization (prevent clipping while keeping rich headroom)
    let peak = mix.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
    if peak > 0.85 {
        let scale = 0.85 / peak;
        for s in &mut mix {
            *s *= scale;
        }
    }
    Some(mix)
}

/// Loops an external stereo PCM buffer smoothly to `target_frames` with an equal-power crossfade.
pub fn loop_pcm_with_crossfade(src: Vec<f32>, target_frames: usize, sample_rate: u32) -> Vec<f32> {
    let src_frames = src.len() / 2;
    if src_frames == 0 || target_frames == 0 {
        return vec![0.0; target_frames * 2];
    }
    if src_frames >= target_frames {
        return src[..target_frames * 2].to_vec();
    }
    let xfade = ((sample_rate as f32 * 1.2) as usize).min(src_frames / 4);
    let step = (src_frames - xfade).max(1);
    let mut out = vec![0.0f32; target_frames * 2];
    let mut cursor = 0usize;
    let mut first = true;

    while cursor < target_frames {
        let copy_len = src_frames.min(target_frames - cursor);
        for i in 0..copy_len {
            let dst = cursor + i;
            let mut g = 1.0f32;
            if !first && xfade > 0 && i < xfade {
                let p = i as f32 / xfade as f32;
                g *= (p * std::f32::consts::FRAC_PI_2).sin();
            }
            if xfade > 0
                && i >= src_frames.saturating_sub(xfade)
                && cursor + src_frames < target_frames
            {
                let rem = src_frames - 1 - i;
                let p = rem as f32 / xfade as f32;
                g *= (p * std::f32::consts::FRAC_PI_2).sin();
            }
            out[dst * 2] += src[i * 2] * g;
            out[dst * 2 + 1] += src[i * 2 + 1] * g;
        }
        cursor += step;
        first = false;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_16_builtin_bgm_tracks_synthesize_cleanly_without_clipping() {
        let catalog = list_bgm_catalog(None, None);
        let builtins: Vec<_> = catalog
            .iter()
            .filter(|e| e.scope == AssetScope::Builtin)
            .collect();
        assert_eq!(builtins.len(), 16);

        for entry in builtins {
            let pcm = synth_builtin_bgm(&entry.id, 4.0, 48_000, 2026)
                .unwrap_or_else(|| panic!("missing builtin bgm {}", entry.id));
            assert_eq!(pcm.len(), 4 * 48_000 * 2);
            let peak = pcm.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            assert!(
                peak > 0.04 && peak <= 0.90,
                "BGM '{}' peak out of clean musical range: {peak}",
                entry.id
            );
            assert!(pcm.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn crossfade_loop_extends_short_audio_smoothly() {
        let short = vec![0.4f32; 48_000 * 2]; // 1s
        let looped = loop_pcm_with_crossfade(short, 48_000 * 3, 48_000);
        assert_eq!(looped.len(), 48_000 * 3 * 2);
        assert!(looped.iter().all(|v| v.is_finite() && v.abs() <= 0.9));
    }
}
