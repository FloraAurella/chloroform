use crate::schema::{AnalogStylePreset, SlideTheme};
use anyhow::{bail, Context, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use vstruc_core::{AudioBed, BedKind, EffectConfig, Rgba};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FrameStyle {
    #[default]
    None,
    Simple,
    /// Classic Chinese festive vermilion-red & gold double ornamental frame.
    DoubleGold,
    /// Local TV evening news studio border & bottom lower-third guide.
    NewsBar,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TemplatePalette {
    pub bg: Rgba,
    pub fg: Rgba,
    pub accent: Rgba,
    pub border: Rgba,
    #[serde(default = "default_danger")]
    pub danger: Rgba,
}

fn default_danger() -> Rgba {
    Rgba::BLOOD_RED
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct StationBugOverlay {
    /// Station name printed next to or beneath logo (e.g. "回县电视台").
    pub text: String,
    /// Optional corner station logo SVG or PNG.
    #[serde(default)]
    pub logo: Option<PathBuf>,
    #[serde(default = "default_bug_color")]
    pub color: Rgba,
    #[serde(default = "default_shadow_black")]
    pub shadow_color: Rgba,
}

fn default_bug_color() -> Rgba {
    Rgba::rgb(252, 250, 244)
}
fn default_shadow_black() -> Rgba {
    Rgba::new(0, 0, 0, 235)
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DisclaimerOverlay {
    /// Top-right persistent disclaimer or channel badge (e.g. "本片含惊悚恐怖虚构内容请谨慎观看！").
    pub text: String,
    #[serde(default = "default_disclaimer_color")]
    pub color: Rgba,
    #[serde(default = "default_shadow_black")]
    pub shadow_color: Rgba,
}

fn default_disclaimer_color() -> Rgba {
    Rgba::rgb(255, 240, 210)
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TickerOverlay {
    /// Persistent scrolling bottom cable TV news/hotline ticker.
    pub text: String,
    #[serde(default = "default_ticker_bg")]
    pub bg_color: Rgba,
    #[serde(default = "default_ticker_fg")]
    pub text_color: Rgba,
    #[serde(default = "default_ticker_speed")]
    pub speed_px_per_sec: f32,
}

fn default_ticker_bg() -> Rgba {
    Rgba::new(14, 34, 96, 225)
}
fn default_ticker_fg() -> Rgba {
    Rgba::rgb(255, 234, 128)
}
fn default_ticker_speed() -> f32 {
    125.0
}

/// Complete, data-driven channel template definition.
/// Used identically for all 8 built-in channels AND agent-created custom YAML templates!
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ChannelTemplate {
    pub id: String,
    pub name: String,
    pub description: String,
    #[serde(default = "default_w_43")]
    pub width: u32,
    #[serde(default = "default_h_720")]
    pub height: u32,
    #[serde(default = "default_fps_30")]
    pub fps: u32,
    #[serde(default)]
    pub retro_fx: AnalogStylePreset,
    /// Optional fine-grained custom post-process FX list (overrides `retro_fx` if non-empty).
    #[serde(default)]
    pub custom_fx: Vec<EffectConfig>,
    #[serde(default)]
    pub default_theme: SlideTheme,
    pub palette: TemplatePalette,
    #[serde(default)]
    pub station_bug: Option<StationBugOverlay>,
    #[serde(default)]
    pub disclaimer_tag: Option<DisclaimerOverlay>,
    #[serde(default)]
    pub bottom_ticker: Option<TickerOverlay>,
    #[serde(default)]
    pub frame_style: FrameStyle,
    #[serde(default)]
    pub audio_beds: Vec<AudioBed>,
    #[serde(default)]
    pub recommended_scenes: Vec<String>,
    /// True for agent-created YAML templates loaded from `.vstruc/templates/`.
    #[serde(default)]
    pub is_custom: bool,
    #[serde(default)]
    pub source_path: Option<PathBuf>,
}

fn default_w_43() -> u32 {
    960
}
fn default_h_720() -> u32 {
    720
}
fn default_fps_30() -> u32 {
    30
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChannelInfo {
    pub id: String,
    pub name: String,
    pub is_custom: bool,
    pub default_resolution: String,
    pub aspect_ratio: String,
    pub visual_style: String,
    pub recommended_scenes: Vec<String>,
    pub description: String,
    pub source_path: Option<PathBuf>,
}

impl ChannelTemplate {
    pub fn to_info(&self) -> ChannelInfo {
        let aspect = if self.width * 10 > self.height * 15 {
            "16:9"
        } else if self.height > self.width {
            "9:16"
        } else {
            "4:3"
        };
        let style_name = if !self.custom_fx.is_empty() {
            "custom_fx".to_string()
        } else {
            serde_json::to_value(self.retro_fx)
                .ok()
                .and_then(|v| v.as_str().map(|s| s.to_string()))
                .unwrap_or_else(|| "vhs1996".into())
        };
        ChannelInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            is_custom: self.is_custom,
            default_resolution: format!("{}x{}", self.width, self.height),
            aspect_ratio: aspect.into(),
            visual_style: style_name,
            recommended_scenes: self.recommended_scenes.clone(),
            description: self.description.clone(),
            source_path: self.source_path.clone(),
        }
    }
}

/// All 8 built-in channel templates.
pub fn builtin_templates() -> Vec<ChannelTemplate> {
    vec![
        ChannelTemplate {
            id: "vhs_archive".into(),
            name: "90年代老电视/内部培训录像带".into(),
            description: "经典模拟恐怖风格：蓝底/纸质/CRT暗底、4:3微曲扫描线、VHS色度偏移、监控时间码与广播滤波器。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::Vhs1996,
            custom_fx: vec![],
            default_theme: SlideTheme::EasBlue,
            palette: TemplatePalette {
                bg: Rgba::EAS_BLUE,
                fg: Rgba::rgb(240, 244, 255),
                accent: Rgba::rgb(176, 198, 240),
                border: Rgba::rgb(140, 170, 230),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::Simple,
            audio_beds: default_vhs_beds(),
            recommended_scenes: svec(&[
                "color_bars",
                "title_card",
                "rule_slide",
                "image_card",
                "cctv_feed",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "county_tv".into(),
            name: "90年代中式县城电视台 / 商业广告与少儿美食频道".into(),
            description: "《回县好滋味 / 迎春布艺》同款中式县城电视风：暖色高饱和有线电视色偏、大红金框民俗喜庆画风与突兀恐怖谷反差、常驻左上台标与免责提示。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::WarmCableTv,
            custom_fx: vec![],
            default_theme: SlideTheme::CountyRedGold,
            palette: TemplatePalette {
                bg: Rgba::rgb(168, 28, 18),
                fg: Rgba::rgb(255, 248, 224),
                accent: Rgba::rgb(255, 214, 72),
                border: Rgba::rgb(242, 192, 56),
                danger: Rgba::rgb(220, 20, 20),
            },
            station_bug: Some(StationBugOverlay {
                text: "县电视台".into(),
                logo: None,
                color: Rgba::rgb(255, 252, 242),
                shadow_color: Rgba::new(0, 0, 0, 245),
            }),
            disclaimer_tag: Some(DisclaimerOverlay {
                text: "本片含惊悚恐怖虚构内容请谨慎观看！".into(),
                color: Rgba::rgb(255, 244, 212),
                shadow_color: Rgba::new(0, 0, 0, 240),
            }),
            bottom_ticker: None,
            frame_style: FrameStyle::DoubleGold,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::RetroTvMuzak,
                    gain: 0.14,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.06,
                },
                AudioBed {
                    kind: BedKind::CrtWhine,
                    gain: 0.045,
                },
            ],
            recommended_scenes: svec(&[
                "color_bars",
                "tv_broadcast",
                "title_card",
                "rule_slide",
                "image_card",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "local_news".into(),
            name: "90年代地方电视台晚间新闻 / 民生播报频道".into(),
            description: "《回县新闻》同款地方晚间新闻风：左上台标、蓝金/红标新闻下三栏标题条、底部黄色滚动新闻热线、实拍/监控新闻窗与信号异常。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::WarmCableTv,
            custom_fx: vec![],
            default_theme: SlideTheme::NewsStudio,
            palette: TemplatePalette {
                bg: Rgba::rgb(12, 32, 88),
                fg: Rgba::rgb(246, 248, 255),
                accent: Rgba::rgb(252, 212, 74),
                border: Rgba::rgb(196, 34, 34),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: Some(StationBugOverlay {
                text: "地方新闻频道".into(),
                logo: None,
                color: Rgba::WHITE,
                shadow_color: Rgba::new(0, 0, 0, 240),
            }),
            disclaimer_tag: Some(DisclaimerOverlay {
                text: "晚间直播 LIVE".into(),
                color: Rgba::rgb(255, 224, 118),
                shadow_color: Rgba::new(0, 0, 0, 235),
            }),
            bottom_ticker: Some(TickerOverlay {
                text: "【晚间民生快讯】夜间出行请遵守治安规定 · 异常情况请拨打值班热线：0571-8819XXXX · 请勿在凌晨独自前往城郊老区……".into(),
                bg_color: Rgba::new(10, 26, 78, 232),
                text_color: Rgba::rgb(255, 234, 128),
                speed_px_per_sec: 120.0,
            }),
            frame_style: FrameStyle::NewsBar,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::CrtWhine,
                    gain: 0.055,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.065,
                },
                AudioBed {
                    kind: BedKind::AnalogDrone,
                    gain: 0.08,
                },
            ],
            recommended_scenes: svec(&[
                "color_bars",
                "tv_broadcast",
                "cctv_feed",
                "rule_slide",
                "cable_schedule",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "cable_epg".into(),
            name: "深夜有线电视点播台 / 节目预告蓝屏".into(),
            description: "《回县点播台 / 深夜看电视》同款有线点播蓝屏风：经典宝蓝/靛紫节目预告表、观众点歌热线留言板、深夜孤寂感与突兀血红篡改节目行。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::AgedVcd,
            custom_fx: vec![],
            default_theme: SlideTheme::CableBlue,
            palette: TemplatePalette {
                bg: Rgba::rgb(18, 30, 118),
                fg: Rgba::rgb(245, 248, 255),
                accent: Rgba::rgb(255, 232, 92),
                border: Rgba::rgb(142, 178, 255),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: Some(StationBugOverlay {
                text: "有线点播台".into(),
                logo: None,
                color: Rgba::rgb(255, 242, 160),
                shadow_color: Rgba::new(0, 0, 0, 240),
            }),
            disclaimer_tag: Some(DisclaimerOverlay {
                text: "CH-14 点播导视".into(),
                color: Rgba::rgb(200, 224, 255),
                shadow_color: Rgba::new(0, 0, 0, 230),
            }),
            bottom_ticker: Some(TickerOverlay {
                text: "欢迎致电本台点歌留言热线：168-99404  ·  午夜零点后请勿重复点播 04 号节目……".into(),
                bg_color: Rgba::new(8, 16, 68, 235),
                text_color: Rgba::rgb(255, 236, 118),
                speed_px_per_sec: 115.0,
            }),
            frame_style: FrameStyle::Simple,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::RetroTvMuzak,
                    gain: 0.16,
                },
                AudioBed {
                    kind: BedKind::MainsHum60Hz,
                    gain: 0.05,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.05,
                },
            ],
            recommended_scenes: svec(&[
                "color_bars",
                "cable_schedule",
                "title_card",
                "rule_slide",
                "tv_broadcast",
                "subliminal",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "noir_sketch".into(),
            name: "极简黑底手绘简笔画规则怪谈".into(),
            description: "《妈妈留的纸条》同款黑底极简美学：16:9细腻暗颗粒画布、左上眉标、居中白色线稿SVG/发光红波纹、底部血红删除线字幕、红光横滚弹幕与发光红字收尾。".into(),
            width: 1280,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::NoirFilm,
            custom_fx: vec![],
            default_theme: SlideTheme::NoirMinimal,
            palette: TemplatePalette {
                bg: Rgba::rgb(7, 7, 8),
                fg: Rgba::rgb(236, 234, 230),
                accent: Rgba::rgb(142, 140, 138),
                border: Rgba::rgb(64, 62, 62),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::None,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::NoirRain,
                    gain: 0.13,
                },
                AudioBed {
                    kind: BedKind::DarkAmbientPad,
                    gain: 0.10,
                },
            ],
            recommended_scenes: svec(&[
                "title_card",
                "sketch_card",
                "waveform_card",
                "chapter_card",
                "marquee_crawl",
                "subliminal",
                "ending_credits",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "eas_alert".into(),
            name: "深夜紧急广播 / 异常气象警报频道".into(),
            description: "官方应急防灾广播风：高对比黑底红框/蓝底警告条、EAS双音警报（853+960Hz）、醒目警戒横幅与异常接管。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::EasBroadcast,
            custom_fx: vec![],
            default_theme: SlideTheme::EasRed,
            palette: TemplatePalette {
                bg: Rgba::rgb(9, 8, 10),
                fg: Rgba::rgb(245, 242, 240),
                accent: Rgba::rgb(235, 68, 68),
                border: Rgba::rgb(196, 36, 36),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::Simple,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::MainsHum60Hz,
                    gain: 0.09,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.07,
                },
                AudioBed {
                    kind: BedKind::AnalogDrone,
                    gain: 0.10,
                },
            ],
            recommended_scenes: svec(&[
                "color_bars",
                "title_card",
                "rule_slide",
                "marquee_crawl",
                "cctv_feed",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "scp_dossier".into(),
            name: "机密异常卷宗 / 收容终端频道".into(),
            description: "基金会档案与机密终端风：16:9冷灰暗底、顶部机密红章栏、高频黑条[REDACTED]涂抹、黑白证据图与音频波形记录。".into(),
            width: 1280,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::DossierTerminal,
            custom_fx: vec![],
            default_theme: SlideTheme::DossierDark,
            palette: TemplatePalette {
                bg: Rgba::rgb(12, 15, 19),
                fg: Rgba::rgb(225, 230, 236),
                accent: Rgba::rgb(156, 170, 186),
                border: Rgba::rgb(92, 106, 124),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::Simple,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::DarkAmbientPad,
                    gain: 0.12,
                },
                AudioBed {
                    kind: BedKind::MainsHum60Hz,
                    gain: 0.06,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.05,
                },
            ],
            recommended_scenes: svec(&[
                "title_card",
                "chapter_card",
                "rule_slide",
                "image_card",
                "waveform_card",
                "cctv_feed",
                "ending_credits",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "retro_os".into(),
            name: "千禧年 Win95/98 桌面与本地诡异文档".into(),
            description: "复古电脑桌面怪谈风：经典灰蓝立体窗框、弹出式警告对话框、连环崩溃报错叠加与老式CRT显示器颗粒感。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::RetroMonitor,
            custom_fx: vec![],
            default_theme: SlideTheme::RetroWin95,
            palette: TemplatePalette {
                bg: Rgba::rgb(0, 68, 74),
                fg: Rgba::rgb(16, 16, 18),
                accent: Rgba::rgb(228, 232, 238),
                border: Rgba::rgb(192, 196, 200),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::None,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::CrtWhine,
                    gain: 0.075,
                },
                AudioBed {
                    kind: BedKind::AnalogDrone,
                    gain: 0.08,
                },
            ],
            recommended_scenes: svec(&[
                "title_card",
                "os_dialog",
                "rule_slide",
                "image_card",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "camcorder_dv".into(),
            name: "千禧年家用 Hi8/DV 红外夜视探灵实录".into(),
            description: "纯正伪纪录模拟恐怖风：索尼 Handycam 青绿红外 NightShot、中心手电筒过曝暗角、呼吸感手持微晃、四角像素 OSD 与 VHS 底部磁头切换撕裂雪花带，可直连 3D 沙盒。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::CamcorderNightshot,
            custom_fx: vec![],
            default_theme: SlideTheme::NightshotGreen,
            palette: TemplatePalette {
                bg: Rgba::rgb(6, 12, 9),
                fg: Rgba::rgb(220, 246, 224),
                accent: Rgba::rgb(138, 228, 162),
                border: Rgba::rgb(78, 134, 92),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::None,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::CamcorderMotor,
                    gain: 0.14,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.08,
                },
            ],
            recommended_scenes: svec(&[
                "camcorder_pov",
                "scene_3d",
                "cctv_feed",
                "title_card",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "uncanny_archive".into(),
            name: "曼德拉式黑白恐怖谷档案 / 伪人识别带".into(),
            description: "纯黑深渊 + 极高对比黑白过曝影像、眼部黑条遮挡肖像、窒息慢推镜、朴素白字直面观众对话、长死寂留白与低频次声压迫。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::UncannyMonochrome,
            custom_fx: vec![],
            default_theme: SlideTheme::UncannyVoid,
            palette: TemplatePalette {
                bg: Rgba::rgb(3, 3, 4),
                fg: Rgba::rgb(240, 240, 238),
                accent: Rgba::rgb(150, 150, 152),
                border: Rgba::rgb(72, 72, 76),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::None,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::AnalogDrone,
                    gain: 0.11,
                },
                AudioBed {
                    kind: BedKind::TapeHiss,
                    gain: 0.06,
                },
            ],
            recommended_scenes: svec(&[
                "uncanny_portrait",
                "title_card",
                "clinical_test",
                "rule_slide",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "midnight_signal".into(),
            name: "午夜收播频道 / Local 58 模拟信号劫持".into(),
            description: "深夜停播后的幽蓝深黑信号屏、多径射频重影（RF Ghosting）、水平行同步撕裂、VHF 雪花噪点与单色天文/指令矢量图劫持。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::MidnightBroadcast,
            custom_fx: vec![],
            default_theme: SlideTheme::SignalBlueBlack,
            palette: TemplatePalette {
                bg: Rgba::rgb(7, 12, 28),
                fg: Rgba::rgb(228, 238, 252),
                accent: Rgba::rgb(148, 186, 238),
                border: Rgba::rgb(94, 128, 182),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: Some(StationBugOverlay {
                text: "CH-58 午夜测试信号".into(),
                logo: None,
                color: Rgba::rgb(218, 232, 250),
                shadow_color: Rgba::new(0, 0, 0, 240),
            }),
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::Simple,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::DeadChannelSnow,
                    gain: 0.13,
                },
                AudioBed {
                    kind: BedKind::CrtWhine,
                    gain: 0.05,
                },
            ],
            recommended_scenes: svec(&[
                "color_bars",
                "clinical_test",
                "title_card",
                "rule_slide",
                "image_card",
                "subliminal",
                "hijack",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "clinical_reel".into(),
            name: "80年代 16mm 科教 / 心理认知测试胶片".into(),
            description: "老式 16mm 放映机质感：片门微抖（Gate Weave）、漂移竖向胶片划痕、灰尘斑点、泛黄褪色暗部与机械放映机咔哒换片声，表面正经科普实则针对屏幕前的你。".into(),
            width: 960,
            height: 720,
            fps: 24,
            retro_fx: AnalogStylePreset::Film16mmClinical,
            custom_fx: vec![],
            default_theme: SlideTheme::ClinicalReel,
            palette: TemplatePalette {
                bg: Rgba::rgb(214, 206, 186),
                fg: Rgba::rgb(24, 22, 18),
                accent: Rgba::rgb(82, 74, 58),
                border: Rgba::rgb(68, 60, 48),
                danger: Rgba::rgb(168, 24, 22),
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::Simple,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::FilmProjectorLoop,
                    gain: 0.14,
                },
                AudioBed {
                    kind: BedKind::MainsHum60Hz,
                    gain: 0.04,
                },
            ],
            recommended_scenes: svec(&[
                "clinical_test",
                "title_card",
                "uncanny_portrait",
                "rule_slide",
                "image_card",
                "subliminal",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
        ChannelTemplate {
            id: "peephole_cam".into(),
            name: "千禧年老楼猫眼 / 惨白低帧门禁监控".into(),
            description: "强广角猫眼桶形畸变 + 圆形光学暗孔、惨白红外过曝中心、8fps 廉价监控抽帧卡顿感，专门放大中式老楼道门外静止人影的极致窒息感，可直连 3D 沙盒。".into(),
            width: 960,
            height: 720,
            fps: 30,
            retro_fx: AnalogStylePreset::PeepholeIr,
            custom_fx: vec![],
            default_theme: SlideTheme::PeepholeDark,
            palette: TemplatePalette {
                bg: Rgba::rgb(8, 10, 12),
                fg: Rgba::rgb(232, 236, 242),
                accent: Rgba::rgb(162, 174, 188),
                border: Rgba::rgb(96, 106, 118),
                danger: Rgba::BLOOD_RED,
            },
            station_bug: None,
            disclaimer_tag: None,
            bottom_ticker: None,
            frame_style: FrameStyle::None,
            audio_beds: vec![
                AudioBed {
                    kind: BedKind::MainsHum60Hz,
                    gain: 0.075,
                },
                AudioBed {
                    kind: BedKind::AnalogDrone,
                    gain: 0.09,
                },
            ],
            recommended_scenes: svec(&[
                "scene_3d",
                "cctv_feed",
                "camcorder_pov",
                "uncanny_portrait",
                "subliminal",
                "dead_air",
            ]),
            is_custom: false,
            source_path: None,
        },
    ]
}

fn default_vhs_beds() -> Vec<AudioBed> {
    vec![
        AudioBed {
            kind: BedKind::AnalogDrone,
            gain: 0.14,
        },
        AudioBed {
            kind: BedKind::TapeHiss,
            gain: 0.07,
        },
        AudioBed {
            kind: BedKind::MainsHum60Hz,
            gain: 0.045,
        },
    ]
}

fn svec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

pub fn default_template_search_dirs(script_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(sd) = script_dir {
        dirs.push(sd.join("assets_lib").join("templates"));
        dirs.push(sd.join(".vstruc").join("assets").join("templates"));
        dirs.push(sd.join(".vstruc").join("templates"));
        if let Some(parent) = sd.parent() {
            dirs.push(parent.join("assets_lib").join("templates"));
            dirs.push(parent.join(".vstruc").join("templates"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join(".vstruc").join("assets").join("templates"));
        dirs.push(cwd.join(".vstruc").join("templates"));
    }
    if let Ok(home) = std::env::var("HOME") {
        let h = PathBuf::from(home).join(".vstruc");
        dirs.push(h.join("assets").join("templates"));
        dirs.push(h.join("templates"));
    }
    dirs
}

/// Discovers all built-in templates plus any agent-created custom YAML templates in search dirs.
pub fn discover_all_templates(search_dirs: &[PathBuf]) -> Vec<ChannelTemplate> {
    let mut list = builtin_templates();
    let mut seen_custom = std::collections::HashSet::new();

    for dir in search_dirs {
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(dir) {
            let mut paths: Vec<PathBuf> = entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    matches!(
                        p.extension().and_then(|e| e.to_str()),
                        Some("yaml" | "yml" | "json")
                    )
                })
                .collect();
            paths.sort();
            for path in paths {
                if let Ok(mut tmpl) = load_template_file(&path) {
                    tmpl.is_custom = true;
                    tmpl.source_path = Some(path.clone());
                    if seen_custom.insert(tmpl.id.clone()) {
                        // Replace builtin if same id, otherwise append
                        if let Some(slot) = list.iter_mut().find(|t| t.id == tmpl.id) {
                            *slot = tmpl;
                        } else {
                            list.push(tmpl);
                        }
                    }
                }
            }
        }
    }
    list
}

/// Lists all available channels (built-in + custom templates) for CLI / AI agents.
pub fn list_channels() -> Vec<ChannelInfo> {
    let dirs = default_template_search_dirs(None);
    discover_all_templates(&dirs)
        .into_iter()
        .map(|t| t.to_info())
        .collect()
}

/// Resolves a channel id (supports hyphens or underscores, custom YAML templates, or built-ins).
pub fn resolve_template(channel_id: &str, search_dirs: &[PathBuf]) -> Result<ChannelTemplate> {
    let normalized = channel_id.trim().replace('-', "_").to_ascii_lowercase();
    let all = discover_all_templates(search_dirs);
    if let Some(found) = all
        .into_iter()
        .find(|t| t.id.replace('-', "_").to_ascii_lowercase() == normalized)
    {
        return Ok(found);
    }
    bail!(
        "Unknown channel/template '{channel_id}'. Run `vstruc channels` to list built-in and custom templates, or `vstruc template create {channel_id} ...` to create one."
    )
}

pub fn load_template_file(path: &Path) -> Result<ChannelTemplate> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("Failed reading template {}", path.display()))?;
    let mut tmpl: ChannelTemplate = if path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("json"))
        .unwrap_or(false)
    {
        serde_json::from_str(&raw)?
    } else {
        serde_yaml::from_str(&raw)?
    };
    tmpl.is_custom = true;
    tmpl.source_path = Some(path.to_path_buf());
    Ok(tmpl)
}

pub fn save_custom_template(tmpl: &ChannelTemplate, target_dir: &Path) -> Result<PathBuf> {
    let id_clean = tmpl.id.trim().replace('-', "_").to_ascii_lowercase();
    if id_clean.is_empty()
        || !id_clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        bail!(
            "Invalid template id '{}': use ASCII letters, digits, underscores, or hyphens.",
            tmpl.id
        );
    }
    std::fs::create_dir_all(target_dir)?;
    let out_path = target_dir.join(format!("{id_clean}.yaml"));
    let mut to_save = tmpl.clone();
    to_save.id = id_clean;
    to_save.is_custom = true;
    to_save.source_path = None;
    let yaml = serde_yaml::to_string(&to_save)?;
    std::fs::write(&out_path, yaml)?;
    Ok(out_path)
}

/// Parses `#RRGGBB` or `#RRGGBBAA` hex color string into `Rgba`.
pub fn parse_hex_color(hex: &str) -> Result<Rgba> {
    let s = hex.trim().trim_start_matches('#');
    match s.len() {
        6 => {
            let r = u8::from_str_radix(&s[0..2], 16)?;
            let g = u8::from_str_radix(&s[2..4], 16)?;
            let b = u8::from_str_radix(&s[4..6], 16)?;
            Ok(Rgba::rgb(r, g, b))
        }
        8 => {
            let r = u8::from_str_radix(&s[0..2], 16)?;
            let g = u8::from_str_radix(&s[2..4], 16)?;
            let b = u8::from_str_radix(&s[4..6], 16)?;
            let a = u8::from_str_radix(&s[6..8], 16)?;
            Ok(Rgba::new(r, g, b, a))
        }
        _ => bail!("Invalid hex color '{hex}'. Expected #RRGGBB or #RRGGBBAA."),
    }
}
