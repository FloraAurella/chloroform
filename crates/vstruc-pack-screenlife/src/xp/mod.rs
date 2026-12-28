//! Qingchuan: optical dimensions are 1280×720 reference pixels, independent of camera.
mod apps;
mod art;
mod shell;
use crate::{
    icons::*,
    state::{DesktopState, ImeOverlayState, InputTrack},
    widgets::{bevel, focused, ornament, simple_text},
    DesktopOs,
};
pub(crate) use apps::{explorer_file_center, qq_input_rect};
pub(crate) use art::icon;
pub(crate) use shell::{apply, bar, preview_cursor, taskbar_tab_center, Shell};
use unicode_segmentation::UnicodeSegmentation;
use vstruc_core::{ImageFit, Layer, NormRect, Rgba, TextAlign};
use vstruc_render::text::TextCompiler;

pub(crate) const XP_FONT: &str = "xp-serif";
const INK: u32 = 0x101522;
const WHITE: u32 = 0xffffff;
const BLUE: u32 = 0x316ac5;
const H: f32 = 684.;

fn rgb(c: u32) -> Rgba {
    Rgba::rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> NormRect {
    NormRect::new(x / 1280., y / 720., w / 1280., h / 720.)
}
fn px(r: NormRect) -> (f32, f32, f32, f32) {
    (r.x * 1280., r.y * 720., r.w * 1280., r.h * 720.)
}
fn fit_xp_label(tc: &mut TextCompiler, text: &str, w: f32, fs: f32, bold: bool) -> String {
    let text = text.lines().next().unwrap_or_default();
    let mut measure = |t: &str| {
        tc.measure_text_bounds(t, 4096., fs, 1.35, Some(XP_FONT), bold)
            .0
    };
    if measure(text) <= w {
        return text.to_owned();
    }
    for (end, _) in text.char_indices().rev() {
        let label = format!("{}…", text[..end].trim_end());
        if measure(&label) <= w {
            return label;
        }
    }
    String::new()
}
fn file(name: &str, video: bool) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if !video {
        if lower.ends_with(".doc") || lower.ends_with(".docx") {
            return "word";
        }
        if name.ends_with(['/', '\\']) {
            return "folder";
        }
    }
    file_kind(name, video)
}
fn desktop_key(name: &str) -> &'static str {
    if name.contains("光驱") {
        return "cd";
    }
    if name.contains("移动") || name.contains("U盘") {
        return "usb";
    }
    if name.contains("磁盘") {
        return "drive";
    }
    match desktop_icon_svg(name) {
        SVG_ICON_MY_COMPUTER => "computer",
        SVG_ICON_RECYCLE_BIN => "bin",
        SVG_ICON_IE => "browser",
        SVG_ICON_QQ_SHORTCUT => "qq",
        SVG_ICON_MEDIA_PLAYER => "player",
        SVG_ICON_WORD => "word",
        _ if name.contains("文档") => "documents",
        _ if name.contains('.') => file(name, false),
        _ => "folder",
    }
}
fn filename(tc: &mut TextCompiler, s: &str, w: f32, size: f32) -> String {
    let clean = s.trim_end_matches(['/', '\\']);
    let Some((stem, ext)) = clean.rsplit_once('.') else {
        return fit_xp_label(tc, clean, w, size, false);
    };
    let mut fits = |t: &str| {
        tc.measure_text_bounds(t, 4096., size, 1.35, Some(XP_FONT), false)
            .0
            <= w
    };
    if fits(clean) {
        return clean.into();
    }
    let mut out = format!("….{ext}");
    if !fits(&out) {
        return fit_xp_label(tc, clean, w, size, false);
    }
    for (i, c) in stem.grapheme_indices(true) {
        let next = format!("{}….{ext}", &stem[..i + c.len()]);
        if !fits(&next) {
            break;
        }
        out = next;
    }
    out
}
struct Ui<'a> {
    s: &'a DesktopState,
    tc: &'a mut TextCompiler,
    l: &'a mut Vec<Layer>,
}
impl Ui<'_> {
    fn classic(&self) -> bool {
        self.s.config.os == DesktopOs::XpClassic
    }
    fn face(&self) -> u32 {
        if self.classic() {
            0xd4d0c8
        } else {
            0xece9d8
        }
    }
    fn svg(&mut self, x: f32, y: f32, w: f32, h: f32, content: &str) {
        self.l.push(ornament(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" preserveAspectRatio="none">{content}</svg>"##
            ),
            rect(x, y, w, h),
        ))
    }
    fn art(&mut self, key: &str, x: f32, y: f32, n: f32) {
        self.l.push(ornament(icon(key, n), rect(x, y, n, n)))
    }
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, c: u32) {
        self.l.push(Layer::SolidRect {
            rect: rect(x, y, w, h),
            color: rgb(c),
            border_color: None,
            border_width: 0.,
        })
    }
    fn shadow(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        alpha: u8,
        blur: f32,
        dy: f32,
    ) {
        self.l.push(Layer::RoundedRect {
            rect: rect(x, y, w, h),
            radius_px: radius,
            color: Rgba::new(0, 0, 0, 0),
            gradient_end_color: None,
            border_color: None,
            border_width: 0.,
            shadow_color: Some(Rgba::new(8, 16, 36, alpha)),
            shadow_blur_px: blur,
            shadow_offset_y: dy,
            clip_rect: None,
            scroll_y_start: 0.,
            scroll_y_end: 0.,
            visible_start: 0.,
            visible_end: 1.,
        })
    }
    fn bevel(&mut self, x: f32, y: f32, w: f32, h: f32, down: bool) {
        self.svg(x, y, w, h, &bevel(1., 1., w - 2., h - 2., down))
    }
    fn field(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if self.classic() {
            self.bevel(x, y, w, h, true)
        } else {
            self.fill(x, y, w, h, 0x7b9ebd)
        }
        let b = if self.classic() { 2. } else { 1. };
        self.fill(x + b, y + b, w - 2. * b, h - 2. * b, WHITE)
    }
    fn label(
        &mut self,
        t: &str,
        x: f32,
        y: f32,
        w: f32,
        size: f32,
        c: u32,
        bold: bool,
        center: bool,
    ) {
        if w < size {
            return;
        }
        let t = fit_xp_label(self.tc, t, w - 1., size, bold);
        if t.is_empty() {
            return;
        }
        self.l.push(simple_text(
            &t,
            rect(x, y, w, size * 1.62),
            size,
            rgb(c),
            if center {
                TextAlign::Center
            } else {
                TextAlign::Left
            },
            bold,
            None,
            Some(XP_FONT),
        ));
    }
    fn text(&mut self, t: &str, x: f32, y: f32, w: f32) {
        self.label(t, x, y, w, 12., INK, false, false)
    }
    fn button(&mut self, t: &str, x: f32, y: f32, w: f32, default: bool, disabled: bool) {
        if self.classic() {
            if default {
                self.fill(x - 1., y - 1., w + 2., 25., 0)
            }
            self.bevel(x, y, w, 23., false)
        } else if disabled {
            self.svg(
                x,
                y,
                w,
                23.,
                &format!(
                    r##"<rect x=".5" y=".5" width="{}" height="22" rx="3" stroke="#c4c2b6" fill="#f4f3ee"/>"##,
                    w - 1.
                ),
            );
        } else {
            let rim = if default { "#f6b345" } else { "#fff" };
            self.svg(
                x,
                y,
                w,
                23.,
                &format!(
                    r##"<defs><linearGradient id="b" x2="0" y2="1"><stop stop-color="#fff"/><stop offset=".78" stop-color="#eeede5"/><stop offset="1" stop-color="#c8c3b3"/></linearGradient></defs><rect x=".5" y=".5" width="{}" height="22" rx="3" stroke="#31547d" fill="url(#b)"/><rect x="2" y="2" width="{}" height="19" rx="2" fill="none" stroke="{rim}" stroke-width="2"/>"##,
                    w - 1.,
                    w - 4.
                ),
            );
        }
        self.label(
            t,
            x + 2.,
            y + 4.,
            w - 4.,
            12.,
            if disabled { 0x999790 } else { INK },
            false,
            true,
        );
    }
    fn tab(&mut self, t: &str, x: f32, y: f32, w: f32, active: bool) {
        let h = if active { 24. } else { 22. };
        let ty = if active { y } else { y + 2. };
        if self.classic() {
            let face = self.face();
            self.svg(
                x,
                ty,
                w,
                h,
                &format!(
                    r##"<path d="M0 {h}V2L2 0H{w2}L{w} 2V{h}" fill="#{face:06x}"/><path d="M.5 {h}V2L2 .5H{w2}" fill="none" stroke="#fff"/><path d="M{w1} 2V{h}" fill="none" stroke="#404040"/><path d="M{w2} 2V{h}" fill="none" stroke="#808080"/>"##,
                    w1 = w - 0.5,
                    w2 = w - 1.5
                ),
            );
            if active {
                self.fill(x + 1., ty + h - 1., w - 2., 3., face);
            }
        } else if active {
            // Authentic XP Luna active tab: warm orange-amber top strip, open bottom seamlessly merging into white sheet
            self.svg(
                x,
                ty,
                w,
                h + 2.,
                &format!(
                    r##"<path d="M.5 {hb}V3Q.5 .5 3 .5H{w3}Q{w1} .5 {w1} 3V{hb}" fill="#ffffff" stroke="#919b9c"/><path d="M1.5 2H{w2}" stroke="#e68b2c" stroke-width="2"/><path d="M2 3.5H{w2}" stroke="#ffc73c" stroke-width="1.2"/>"##,
                    hb = h + 1.5,
                    w1 = w - 0.5,
                    w2 = w - 1.5,
                    w3 = w - 3.
                ),
            );
            self.fill(x + 1., ty + h - 1., w - 2., 4., WHITE);
        } else {
            self.svg(
                x,
                ty,
                w,
                h,
                &format!(
                    r##"<defs><linearGradient id="it" x2="0" y2="1"><stop stop-color="#fbfaf6"/><stop offset="1" stop-color="#e3dfd2"/></linearGradient></defs><path d="M.5 {h}V3Q.5 .5 3 .5H{w3}Q{w1} .5 {w1} 3V{h}" fill="url(#it)" stroke="#919b9c"/>"##,
                    w1 = w - 0.5,
                    w3 = w - 3.
                ),
            );
        }
        self.label(
            t,
            x + 2.,
            ty + if active { 5. } else { 4. },
            w - 4.,
            12.,
            INK,
            false,
            true,
        );
    }
    fn chrome(&mut self, id: &str, title: &str, key: &str, r: NormRect, active: bool) {
        let (x, y, w, h) = px(r);
        let classic = self.classic();
        let face = if id == "qq" { 0xc8e4f8 } else { self.face() };
        self.shadow(
            x,
            y,
            w,
            h,
            if classic { 0. } else { 7. },
            if active { 96 } else { 54 },
            if active { 11. } else { 7. },
            3.,
        );
        if classic {
            self.bevel(x, y, w, h, false);
            self.fill(x + 3., y + 3., w - 6., h - 6., face);
            let (a, b) = if active {
                ("#0a246a", "#a6caf0")
            } else {
                ("#7a7a7a", "#bdbdbd")
            };
            self.svg(
                x + 3.,
                y + 3.,
                w - 6.,
                24.,
                &format!(
                    r##"<defs><linearGradient id="t"><stop stop-color="{a}"/><stop offset="1" stop-color="{b}"/></linearGradient></defs><rect width="100%" height="24" fill="url(#t)"/>"##
                ),
            );
        } else {
            let (a, b, c, d) = if active {
                ("#81b6ff", "#075cf1", "#004bd7", "#002e9a")
            } else {
                ("#b9cff8", "#7ea2e3", "#6b8ed2", "#5170aa")
            };
            self.svg(
                x,
                y,
                w,
                h,
                &format!(
                    r##"<defs><linearGradient id="top" x2="0" y2="1"><stop stop-color="{a}"/><stop offset=".1" stop-color="{b}"/><stop offset=".21" stop-color="{c}"/><stop offset=".7" stop-color="{b}"/><stop offset=".91" stop-color="{c}"/><stop offset="1" stop-color="{d}"/></linearGradient></defs><rect x=".6" y=".6" width="{}" height="{}" rx="7" fill="{b}" stroke="{d}"/><path d="M1 30V9Q1 1 9 1H{}Q{} 1 {} 9V30Z" fill="url(#top)"/><path d="M2 {}V9Q2 2 9 2H{}" stroke="{a}" fill="none"/><path d="M{} 9V{}H3" fill="none" stroke="{d}" stroke-width="2"/>"##,
                    w - 1.2,
                    h - 1.2,
                    w - 9.,
                    w - 1.,
                    w - 1.,
                    h - 4.,
                    w - 9.,
                    w - 2.,
                    h - 2.
                ),
            );
            self.fill(x + 4., y + 30., w - 8., h - 34., face);
        }
        self.art(key, x + 7., y + 6., 18.);
        let cap = fit_xp_label(self.tc, title, w - 113., 13., true);
        let title_col = if active {
            WHITE
        } else if classic {
            0xd8d8d8
        } else {
            0xe1ecff
        };
        let title_shadow = if !classic && active {
            Some(rgb(0x13306d))
        } else {
            None
        };
        self.l.push(simple_text(
            &cap,
            rect(x + 29., y + 6., w - 108., 22.),
            13.,
            rgb(title_col),
            TextAlign::Left,
            true,
            title_shadow,
            Some(XP_FONT),
        ));
        for (i, k) in ["close", "max", "min"].iter().enumerate() {
            if i > 0 && id == "dialog" {
                break;
            }
            let bx = x + w - 27. - i as f32 * 22.;
            if classic {
                self.bevel(bx, y + 6., 19., 18., false);
                let d = ["M4 4L14 14M14 4L4 14", "M4 4H14V13H4ZM4 6H14", "M4 13H12"][i];
                self.svg(
                    bx,
                    y + 6.,
                    19.,
                    18.,
                    &format!(r##"<path d="{d}" fill="none" stroke="black" stroke-width="2"/>"##),
                );
            } else {
                let mut btn = ornament(icon(k, 24.), rect(bx, y + 3., 23., 23.));
                if !active {
                    if let Layer::SvgInline { opacity, .. } = &mut btn {
                        *opacity = 0.63
                    }
                }
                self.l.push(btn)
            }
        }
    }
    fn scroll(&mut self, x: f32, y: f32, h: f32, pos: f32) {
        let classic = self.classic();
        self.fill(x, y, 16., h, if classic { 0xe9e7df } else { 0xf5f4ec });
        let thumb = ((h - 32.) * 0.42).max(20.);
        let top = (h - 32. - thumb) * pos + 16.;
        for (dy, height, d) in [
            (0., 16., "M4 10L8 5L12 10Z"),
            (h - 16., 16., "M4 6L8 11L12 6Z"),
            (top, thumb, ""),
        ] {
            if classic {
                self.bevel(x, y + dy, 16., height, false)
            } else {
                self.svg(
                    x,
                    y + dy,
                    16.,
                    height,
                    &format!(
                        r##"<defs><linearGradient id="s"><stop stop-color="#ebf2ff"/><stop offset="1" stop-color="#acc5f4"/></linearGradient></defs><rect x=".5" y=".5" width="15" height="{}" rx="2" fill="url(#s)" stroke="#839ecb"/>"##,
                        height - 1.
                    ),
                );
            }
            if !d.is_empty() {
                self.svg(
                    x,
                    y + dy,
                    16.,
                    16.,
                    &format!(
                        r##"<path d="{d}" fill="{}"/>"##,
                        if classic { "black" } else { "#3d5a92" }
                    ),
                );
            } else if !classic {
                for i in 0..4 {
                    let by = y + dy + height / 2. - 5. + i as f32 * 3.;
                    self.fill(x + 5., by, 6., 1., 0x7793c5);
                    self.fill(x + 5., by + 1., 6., 1., WHITE);
                }
            }
        }
    }
}
pub(crate) fn desktop(s: &DesktopState, tc: &mut TextCompiler, l: &mut Vec<Layer>) {
    let mut u = Ui { s, tc, l };
    for (i, spec) in s.config.icons.iter().take(84).enumerate() {
        let t = spec.label();
        let x = 52. + (i / 7) as f32 * 102.;
        let y = 12. + (i % 7) as f32 * 95.;
        let custom_key = spec.icon_key();
        let resolved_custom = custom_key
            .and_then(|k| s.asset_resolver.resolve(vstruc_core::AssetKind::Icon, k))
            .or_else(|| s.asset_resolver.resolve(vstruc_core::AssetKind::Icon, t));
        let key = custom_key.unwrap_or_else(|| desktop_key(t));
        if let Some(asset) = resolved_custom.and_then(|a| a.path) {
            u.l.push(Layer::Image {
                path: asset,
                rect: rect(x - 23., y, 46., 46.),
                fit: ImageFit::Contain,
                opacity: 1.0,
                opacity_end: None,
                grayscale: false,
                contrast: 1.0,
                zoom_start: 1.0,
                zoom_end: 1.0,
                visible_start: 0.0,
                visible_end: 1.0,
                clip_rect: None,
            });
        } else {
            u.art(key, x - 23., y, 46.);
        }
        if matches!(key, "qq" | "word" | "player" | "browser") {
            u.art("shortcut", x - 23., y + 30., 15.)
        }
        let lines = if t == "Internet Explorer" {
            vec!["Internet", "Explorer"]
        } else if t == "Microsoft Word" {
            vec!["Microsoft", "Word"]
        } else {
            vec![t]
        };
        for (j, name) in lines.into_iter().enumerate() {
            let name = filename(u.tc, name, 99., 12.);
            let ly = y + 48. + j as f32 * 15.;
            // Single clean white desktop label with crisp 1px XP shadow (avoids heavy dark halo on bright clouds)
            u.l.push(simple_text(
                &name,
                rect(x - 50., ly, 100., 20.),
                12.,
                rgb(WHITE),
                TextAlign::Center,
                false,
                Some(Rgba::new(8, 22, 46, 218)),
                Some(XP_FONT),
            ))
        }
    }
}
pub(crate) fn window(
    s: &DesktopState,
    tc: &mut TextCompiler,
    l: &mut Vec<Layer>,
    id: &str,
    ime: Option<&ImeOverlayState>,
    track: Option<&InputTrack>,
) {
    let mut u = Ui { s, tc, l };
    let (title, key) = match id {
        "qq" if s.qq.open => (
            match s.qq.typing_indicator.as_deref() {
                Some(ind) if !ind.is_empty() => format!("与 {} 聊天中 — {ind}", s.qq.contact),
                _ => format!("与 {} 聊天中", s.qq.contact),
            },
            "qq",
        ),
        "explorer" if s.explorer.open => {
            if s.explorer.preview_image.is_some() {
                (
                    format!("{} - Windows 图片和传真查看器", s.explorer.title),
                    "photo",
                )
            } else {
                (s.explorer.title.clone(), "folder")
            }
        }
        "browser" if s.browser.open => (s.browser.page_title.clone(), "browser"),
        "terminal" if s.terminal.open => (s.terminal.title.clone(), "terminal"),
        "notepad" if s.notepad.open => (s.notepad.title.clone(), "text"),
        "viewer" if s.viewer.open => (
            format!("{} - Windows 图片和传真查看器", s.viewer.title),
            "photo",
        ),
        "player" if s.player.open => (s.player.title.clone(), "player"),
        _ => return,
    };
    let mut r = s.window_rect(id);
    if id == "qq" && (s.qq_shake_px.0.abs() > 0.01 || s.qq_shake_px.1.abs() > 0.01) {
        r = NormRect::new(
            (r.x + s.qq_shake_px.0 / 1280.).clamp(0.0, 1.0 - r.w),
            (r.y + s.qq_shake_px.1 / 720.).clamp(0.0, 1.0 - r.h),
            r.w,
            r.h,
        );
    }
    u.chrome(
        id,
        &title,
        key,
        r,
        focused(s, id)
            && s.shell.overlay.is_none()
            && !(id == "terminal" && s.terminal.alert_title.is_some()),
    );
    match id {
        "qq" => u.qq(r, ime, track),
        "terminal" => u.terminal(),
        "notepad" => u.notepad(),
        "viewer" => u.picture_viewer(s.viewer.rect, s.viewer.image.as_deref()),
        "player" => u.player(),
        "explorer" if s.explorer.preview_image.is_some() => {
            u.picture_viewer(s.explorer.rect, s.explorer.preview_image.as_deref())
        }
        _ => u.folder(id == "browser"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile_screenlife_script_with_context, DesktopConfig, ScreenlifeScript, XpProp};
    fn parse(extra: &str, steps: &str) -> ScreenlifeScript {
        serde_yaml::from_str(&format!(
            "meta: {{title: test}}\ndesktop: {{{extra}}}\nsteps:\n{steps}"
        ))
        .unwrap()
    }
    #[test]
    fn legacy_and_dark_are_isolated() {
        let step = "- {action: open_window, window: qq}";
        assert!(parse("os: xp_bliss", step).desktop.xp_assets.is_none());
        let dark = parse("os: dark_monitor, xp_assets: qingchuan_2008", step);
        assert!(
            compile_screenlife_script_with_context(&dark, &Default::default())
                .unwrap_err()
                .to_string()
                .contains("xp_classic")
        );
        let invalid = parse("os: xp_classic", "- {action: xp_shell, show: dismiss}");
        assert!(compile_screenlife_script_with_context(&invalid, &Default::default()).is_err());
    }
    #[test]
    fn custom_wallpaper_and_shell_lifetime() {
        let sc = parse(
            "os: xp_classic, xp_assets: qingchuan_2008, wallpaper: meadow.jpg",
            r#"
- {action: explorer_open, items: [{name: 底片.jpg}]}
- {action: xp_shell, show: select, file: 底片.jpg}
- {action: xp_shell, show: context_menu, highlight: 属性}
- {action: camera_move, camera: {target: explorer}, duration: 1}
- {action: xp_shell, show: properties, size: 42KB}
- {action: xp_shell, show: dismiss}
- {action: xp_shell, show: start_menu}
- {action: focus_window, window: explorer}
"#,
        );
        let t = compile_screenlife_script_with_context(&sc, &Default::default()).unwrap();
        assert!(t.clips.iter().all(
            |c| matches!(&c.layers[0],Layer::Image{path,..}if path.to_str()==Some("meadow.jpg"))
        ));
        let has = |id: &str, label: &str| {
            t.clips
                .iter()
                .find(|c| c.id == id)
                .unwrap()
                .layers
                .iter()
                .any(|l| matches!(l, Layer::TextBox { text, .. } if text.starts_with(label)))
        };
        assert!(has("s04_cam_hold", "属性"));
        assert!(has("s05_shell", "42KB"));
        assert!(!has("s06_shell", "42KB"));
        assert!(has("s07_shell", "关闭计算机"));
        assert!(!t
            .clips
            .last()
            .unwrap()
            .layers
            .iter()
            .any(|l| matches!(l, Layer::TextBox { text, .. } if text.starts_with("关闭计算机"))));
    }
    #[test]
    fn matching_and_optical_sizes() {
        assert_eq!(file("图片.JPG", false), "photo");
        assert_eq!(file("声音.wav", false), "audio");
        assert_eq!(file("a.dat", true), "video");
        assert_eq!(file("z.7Z", false), "archive");
        assert_eq!(file("file", false), "unknown");
        assert_eq!(desktop_key("腾讯QQ"), "qq");
        assert_eq!(avatar_svg("许平"), avatar_svg("许平(41526087)"));
        assert!(!icon("computer", 16.).contains("polish"));
        assert!(icon("computer", 32.).contains("polish"));
        assert!(!icon("computer", 32.).contains("engraving"));
        assert!(icon("computer", 48.).contains("engraving"));
    }
    #[test]
    fn long_chinese_filenames_preserve_suffix() {
        let mut tc = TextCompiler::new(None);
        let name = filename(
            &mut tc,
            "第十七卷最后一张底片冲洗复印存档版本.archive.JPG",
            110.,
            13.,
        );
        assert!(name.ends_with("….JPG"), "{name}");
        assert!(
            tc.measure_text_bounds(&name, 4096., 13., 1.35, Some(XP_FONT), false)
                .0
                <= 110.
        );
    }
    #[test]
    fn folder_display_name_strips_trailing_slash() {
        let mut tc = TextCompiler::new(None);
        assert_eq!(filename(&mut tc, "北站/", 120., 13.), "北站");
        assert_eq!(filename(&mut tc, "证据\\", 120., 13.), "证据");
    }
    #[test]
    fn selection_and_focus() {
        let mut s = DesktopState::new(DesktopConfig::default(), String::new());
        assert!(apply(&mut s, &XpProp::Select { file: "x".into() }).is_err());
        apply(&mut s, &XpProp::StartMenu { highlight: None }).unwrap();
        s.close("explorer");
        assert!(s.shell.overlay.is_none());
    }
}
