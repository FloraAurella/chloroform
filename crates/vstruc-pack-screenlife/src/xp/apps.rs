use super::*;
use crate::state::{InputTrack, QqEntry};
use std::path::Path;

const SIDEBAR_W: f32 = 166.;

fn has_explorer_sidebar(s: &DesktopState) -> bool {
    let (_, _, w, _) = px(s.explorer.rect);
    s.config.os != DesktopOs::XpClassic
        && w >= 660.
        && s.explorer.preview_image.is_none()
        && s.explorer.preview_video.is_none()
}

fn explorer_content_x(s: &DesktopState) -> (f32, f32) {
    let (x, _, w, _) = px(s.explorer.rect);
    if has_explorer_sidebar(s) {
        (x + 6. + SIDEBAR_W, w - 12. - SIDEBAR_W)
    } else {
        (x + 6., w - 12.)
    }
}

// Keep the selected row visible. The shell anchor and the icon use the same grid.
fn grid(s: &DesktopState) -> (usize, usize, usize) {
    let (_, _, _, h) = px(s.explorer.rect);
    let (_, cw_total) = explorer_content_x(s);
    let cols = ((cw_total - 22.) / 138.).clamp(1., 6.) as usize;
    let rows = ((h - 156.) / 122.).max(1.) as usize;
    let start = (s.shell.selected.unwrap_or(0) / cols + 1).saturating_sub(rows) * cols;
    (cols, rows, start)
}

pub(super) fn cell(s: &DesktopState, i: usize) -> (f32, f32, f32) {
    let (_, y, _, _) = px(s.explorer.rect);
    let (cx0, cw_total) = explorer_content_x(s);
    let (cols, _, start) = grid(s);
    let cw = (cw_total - 22.) / cols as f32;
    (
        cx0 + 3. + (0.5 + (i % cols) as f32) * cw,
        y + 174. + (i.saturating_sub(start) / cols) as f32 * 122.,
        cw,
    )
}

/// Exact normalized center of a named file inside the currently open Explorer folder grid.
pub(crate) fn explorer_file_center(s: &DesktopState, file_name: &str) -> Option<(f32, f32)> {
    if !s.explorer.open || s.explorer.preview_image.is_some() || s.explorer.preview_video.is_some()
    {
        return None;
    }
    let idx = s.explorer.items.iter().position(|item| {
        item.name == file_name || item.name.trim_end_matches(['/', '\\']) == file_name
    })?;
    let (cx, cy, _) = cell(s, idx);
    Some((cx.clamp(0., 1279.) / 1280., cy.clamp(0., 719.) / 720.))
}

/// Exact normalized rect of the QQ 2008 message input field (used by cursor, IME, and `qq_input`).
pub(crate) fn qq_input_rect(s: &DesktopState) -> NormRect {
    let (x, y, w, h) = px(s.qq.rect);
    let bottom = y + h - 153.;
    rect(x + 10., bottom + 31., w - 20., 80.)
}

impl Ui<'_> {
    fn image(&mut self, path: &Path, r: NormRect) {
        self.l.push(Layer::Image {
            path: path.to_owned(),
            rect: r,
            fit: ImageFit::Contain,
            opacity: 1.,
            opacity_end: None,
            grayscale: false,
            contrast: 1.,
            zoom_start: 1.,
            zoom_end: 1.,
            visible_start: 0.,
            visible_end: 1.,
            clip_rect: Some(r),
        })
    }

    fn explorer_sidebar(&mut self, x: f32, y: f32, h: f32) {
        let ex = &self.s.explorer;
        // Authentic Windows XP Luna "Common Tasks" blue gradient left sidebar
        self.svg(
            x,
            y,
            SIDEBAR_W,
            h,
            &format!(
                r##"<defs><linearGradient id="sp" x2="0" y2="1"><stop stop-color="#7ba2e7"/><stop offset="1" stop-color="#6375d6"/></linearGradient></defs><rect width="{SIDEBAR_W}" height="{h}" fill="url(#sp)"/>"##
            ),
        );
        let cards: [(&str, &[(&str, &str)]); 3] = [
            (
                "文件和文件夹任务",
                &[
                    ("folder", "创建一个新文件夹"),
                    ("send", "将这个文件夹发布到 Web"),
                    ("network", "共享此文件夹"),
                ],
            ),
            (
                "其它位置",
                &[
                    ("documents", "我的文档"),
                    ("computer", "我的电脑"),
                    ("network", "网上邻居"),
                ],
            ),
            ("详细信息", &[]),
        ];
        let mut cy = y + 10.;
        let cw = SIDEBAR_W - 18.;
        for (ci, (heading, rows)) in cards.iter().enumerate() {
            let body_h = if ci == 2 {
                54.
            } else {
                rows.len() as f32 * 22. + 10.
            };
            if cy + 22. + body_h > y + h - 6. {
                break;
            }
            // Collapsible white-to-periwinkle card header with circular chevron icon
            self.svg(
                x + 9.,
                cy,
                cw,
                22.,
                &format!(
                    r##"<defs><linearGradient id="ch" x2="1" y2="0"><stop stop-color="#ffffff"/><stop offset="1" stop-color="#c6d3f7"/></linearGradient></defs><path d="M0 22V4Q0 0 4 0H{w4}Q{cw} 0 {cw} 4V22Z" fill="url(#ch)"/><circle cx="{cx}" cy="11" r="7" fill="#ffffff" stroke="#7c98d4"/><path d="M{ax1} 12.5L{cx} 8.5L{ax2} 12.5" fill="none" stroke="#215dc6" stroke-width="1.5" stroke-linecap="round"/>"##,
                    w4 = cw - 4.,
                    cx = cw - 12.,
                    ax1 = cw - 15.,
                    ax2 = cw - 9.
                ),
            );
            self.label(
                heading,
                x + 17.,
                cy + 5.,
                cw - 30.,
                11.,
                0x215dc6,
                true,
                false,
            );
            self.fill(x + 9., cy + 22., cw, body_h, 0xd6dff7);
            self.svg(
                x + 9.,
                cy + 22.,
                cw,
                body_h,
                &format!(
                    r##"<rect x=".5" y="0" width="{}" height="{}" fill="none" stroke="#ffffff"/>"##,
                    cw - 1.,
                    body_h - 0.5
                ),
            );
            if ci < 2 {
                for (ri, (ik, label)) in rows.iter().enumerate() {
                    let ry = cy + 27. + ri as f32 * 22.;
                    self.art(ik, x + 16., ry, 14.);
                    self.label(
                        label,
                        x + 35.,
                        ry + 1.,
                        cw - 32.,
                        11.,
                        0x215dc6,
                        false,
                        false,
                    );
                }
            } else {
                let detail_title =
                    if let Some(sel) = self.s.shell.selected.and_then(|i| ex.items.get(i)) {
                        filename(self.tc, &sel.name, cw - 16., 11.)
                    } else {
                        ex.title.clone()
                    };
                let detail_sub = if self.s.shell.selected.is_some() {
                    "已选定项目"
                } else {
                    "系统文件夹"
                };
                self.label(
                    &detail_title,
                    x + 17.,
                    cy + 28.,
                    cw - 16.,
                    11.,
                    0x102854,
                    true,
                    false,
                );
                self.label(
                    detail_sub,
                    x + 17.,
                    cy + 45.,
                    cw - 16.,
                    11.,
                    0x3b4d70,
                    false,
                    false,
                );
                self.label(
                    &format!("共 {} 个对象", ex.items.len()),
                    x + 17.,
                    cy + 61.,
                    cw - 16.,
                    11.,
                    0x3b4d70,
                    false,
                    false,
                );
            }
            cy += 22. + body_h + 10.;
        }
    }

    pub(super) fn folder(&mut self, browser: bool) {
        let s = self.s;
        let ex = &s.explorer;
        let (x, y, w, h) = px(if browser { s.browser.rect } else { ex.rect });
        let classic = self.classic();
        // Subtle Luna Rebar vertical tint across menu/toolbar/address bands
        if !classic {
            self.svg(
                x + 4.,
                y + 30.,
                w - 8.,
                85.,
                r##"<defs><linearGradient id="rb" x2="0" y2="1"><stop stop-color="#f7f5ee"/><stop offset=".28" stop-color="#ece9d8"/><stop offset=".68" stop-color="#f5f3ea"/><stop offset="1" stop-color="#e5e1ce"/></linearGradient></defs><rect width="100%" height="100%" fill="url(#rb)"/>"##,
            );
        }
        self.text(
            "文件(F)    编辑(E)    查看(V)    收藏(A)    工具(T)    帮助(H)",
            x + 13.,
            y + 33.,
            w - 58.,
        );
        // Authentic light Rebar-toned Windows throbber box on top-right of menu bar
        self.fill(x + w - 45., y + 31., 1., 21., 0xb8b5a8);
        self.fill(
            x + w - 44.,
            y + 31.,
            39.,
            21.,
            if classic { 0xe5e3dc } else { 0xf9f8f3 },
        );
        self.art("start", x + w - 34., y + 32., 19.);
        for top in [52., 87.] {
            self.fill(x + 5., y + top, w - 10., 1., 0xb8b5a8);
            self.fill(x + 5., y + top + 1., w - 10., 1., WHITE);
            self.fill(x + 8., y + top + 5., 1., 19., 0xb5b4ac)
        }
        let tools = if browser {
            [
                ("back", "后退"),
                ("forward", ""),
                ("refresh", "刷新"),
                ("home", "主页"),
                ("search", "搜索"),
                ("mail", "邮件"),
            ]
        } else {
            [
                ("back", "后退"),
                ("forward", ""),
                ("up", ""),
                ("search", "搜索"),
                ("folder", "文件夹"),
                ("photo", "视图"),
            ]
        };
        let mut tx = x + 14.;
        for (i, (key, t)) in tools.iter().enumerate() {
            if tx + 78. > x + w {
                break;
            }
            if i == 3 {
                self.fill(tx - 5., y + 57., 1., 26., 0xaba99f)
            }
            let mut a = ornament(icon(key, 26.), rect(tx, y + 57., 26., 26.));
            if i == 1 {
                if let Layer::SvgInline { opacity, .. } = &mut a {
                    *opacity = 0.45
                }
            }
            self.l.push(a);
            tx += 29.;
            if !t.is_empty() {
                self.text(t, tx, y + 63., 42.);
                tx += t.chars().count() as f32 * 13. + 6.
            }
            if i < 2 {
                self.svg(
                    tx,
                    y + 68.,
                    9.,
                    5.,
                    r##"<path d="M0 0H8L4 4Z" fill="black"/>"##,
                );
                tx += 13.
            }
            tx += 6.;
        }
        self.text("地址(D)", x + 14., y + 94., 51.);
        self.field(x + 64., y + 90., w - 136., 22.);
        self.art(
            if browser { "browser" } else { "folder" },
            x + 67.,
            y + 93.,
            16.,
        );
        self.text(
            if browser { &s.browser.url } else { &ex.address },
            x + 87.,
            y + 94.,
            w - 183.,
        );
        // Luna-styled blue dropdown button on address bar (classic retains 3D grey bevel)
        if classic {
            self.bevel(x + w - 92., y + 92., 18., 18., false);
            self.svg(
                x + w - 87.,
                y + 99.,
                9.,
                6.,
                r##"<path d="M0 0H8L4 5Z" fill="#101522"/>"##,
            );
        } else {
            self.svg(
                x + w - 92.,
                y + 92.,
                18.,
                18.,
                r##"<defs><linearGradient id="dd" x2="0" y2="1"><stop stop-color="#e5efff"/><stop offset=".55" stop-color="#bdd5fb"/><stop offset="1" stop-color="#9cbcf5"/></linearGradient></defs><rect x=".5" y=".5" width="17" height="17" rx="2" fill="url(#dd)" stroke="#7c9fd3"/><path d="M5 7H13L9 12Z" fill="#27477a"/>"##,
            );
        }
        self.art("go", x + w - 68., y + 91., 20.);
        self.text("转到", x + w - 45., y + 94., 36.);

        let pane_h = h - 144.;
        self.field(x + 6., y + 115., w - 12., pane_h);
        let sidebar = !browser && has_explorer_sidebar(s);
        if sidebar {
            self.explorer_sidebar(x + 7., y + 116., pane_h - 2.);
        }
        let page = rect(x + 8., y + 117., w - 16., h - 148.);
        let (cols, rows, start) = grid(s);
        self.scroll(
            x + w - 24.,
            y + 117.,
            h - 148.,
            if browser {
                0.15
            } else {
                start as f32 / ex.items.len().saturating_sub(rows * cols).max(1) as f32
            },
        );
        let preview = rect(x + 12., y + 121., w - 40., h - 156.);
        if browser {
            crate::widgets::browser_page(s, self.tc, self.l, page)
        } else if let Some(vid) = &ex.preview_video {
            self.l.push(Layer::Video {
                path: vid.clone(),
                rect: preview,
                fit: ImageFit::Contain,
                opacity: 1.,
                opacity_end: None,
                grayscale: false,
                contrast: 1.,
                zoom_start: 1.,
                zoom_end: 1.,
                trim_start_sec: 0.,
                speed: 1.,
                loop_video: true,
                border_color: None,
                border_width: 0.,
                visible_start: 0.,
                visible_end: 1.,
            })
        } else if let Some(img) = &ex.preview_image {
            self.image(img, preview)
        } else {
            for (i, item) in ex.items.iter().enumerate().skip(start).take(cols * rows) {
                let (cx, cy, cw) = cell(s, i);
                let selected = s.shell.selected == Some(i);
                let key = file(&item.name, item.is_video);
                if let Some(path) = item.path.as_ref().filter(|_| !item.is_video) {
                    self.fill(cx - 53., cy - 39., 107., 80., 0xd2d2d2);
                    if selected {
                        // Authentic 2px XP thumbnail selection frame
                        self.fill(
                            cx - 55.,
                            cy - 41.,
                            109.,
                            82.,
                            if classic { 0x0a246a } else { BLUE },
                        );
                    } else {
                        self.fill(cx - 54., cy - 40., 107., 80., 0xb0b0b0);
                    }
                    self.fill(cx - 53., cy - 39., 105., 78., WHITE);
                    self.image(path, rect(cx - 49., cy - 35., 97., 70.));
                } else {
                    self.art(key, cx - 31., cy - 29., 62.)
                }
                let name = filename(self.tc, &item.name, cw - 16., 13.);
                let tw = self
                    .tc
                    .measure_text_bounds(&name, 4096., 13., 1.35, Some(XP_FONT), false)
                    .0
                    .ceil()
                    + 9.;
                if selected {
                    self.fill(
                        cx - tw / 2.,
                        cy + 43.,
                        tw,
                        21.,
                        if classic { 0x0a246a } else { BLUE },
                    );
                    self.svg(
                        cx - tw / 2.,
                        cy + 43.,
                        tw,
                        21.,
                        &format!(
                            r##"<rect x=".5" y=".5" width="{}" height="20" fill="none" stroke="white" stroke-dasharray="1 2"/>"##,
                            tw - 1.
                        ),
                    )
                }
                self.label(
                    &name,
                    cx - tw / 2.,
                    cy + 45.,
                    tw,
                    13.,
                    if selected { WHITE } else { INK },
                    false,
                    true,
                )
            }
        }
        // Subtle status bar top bevel divider
        self.fill(x + 5., y + h - 28., w - 10., 1., 0xc8c5ba);
        self.fill(x + 5., y + h - 27., w - 10., 1., WHITE);
        let status = if browser {
            "完毕".to_owned()
        } else if let Some(i) = s.shell.selected {
            filename(self.tc, &ex.items[i].name, w - 205., 12.)
        } else {
            format!("{} 个对象", ex.items.len())
        };
        self.art(
            if browser { "browser" } else { "folder" },
            x + 11.,
            y + h - 24.,
            16.,
        );
        self.text(&status, x + 32., y + h - 23., w - 188.);
        self.fill(x + w - 136., y + h - 24., 1., 17., 0x9a988f);
        self.art(
            if browser { "network" } else { "computer" },
            x + w - 128.,
            y + h - 24.,
            17.,
        );
        self.text(
            if browser { "Internet" } else { "我的电脑" },
            x + w - 104.,
            y + h - 23.,
            89.,
        );
        self.svg(
            x + w - 21.,
            y + h - 21.,
            16.,
            16.,
            r##"<path d="M1 15L15 1M6 15L15 6M11 15L15 11" stroke="#88857a"/>"##,
        );
    }

    pub(super) fn terminal(&mut self) {
        let t = &self.s.terminal;
        let (x, y, w, h) = px(t.rect);
        self.fill(x + 5., y + 31., w - 10., h - 36., 0x070a0e);
        self.scroll(x + w - 21., y + 31., h - 36., 0.);
        for (i, line) in std::iter::once(&format!("C:\\> {}", t.command))
            .chain(t.logs.iter())
            .enumerate()
        {
            if 65. + i as f32 * 21. > h {
                break;
            }
            let mut row = simple_text(
                line,
                rect(x + 14., y + 40. + i as f32 * 21., w - 45., 21.),
                14.,
                rgb(0xd4d6d8),
                TextAlign::Left,
                false,
                None,
                Some("monospace"),
            );
            if let Layer::TextBox { clip_rect, .. } = &mut row {
                *clip_rect = Some(rect(x + 12., y + 40. + i as f32 * 21., w - 42., 21.))
            }
            self.l.push(row)
        }
        if let Some(title) = &t.alert_title {
            let dx = (x + w / 2. - 192.).clamp(1., 894.);
            let dy = (y + h / 2. - 77.).clamp(2., H - 166.);
            self.chrome(
                "dialog",
                title,
                "alert",
                rect(dx, dy, 384., 158.),
                focused(self.s, "terminal"),
            );
            self.art("alert", dx + 18., dy + 48., 43.);
            if let Some(body) = &t.alert_body {
                self.l.push(simple_text(
                    body,
                    rect(dx + 74., dy + 43., 293., 45.),
                    13.,
                    rgb(INK),
                    TextAlign::Left,
                    false,
                    None,
                    Some(XP_FONT),
                ))
            }
            if let Some(detail) = &t.alert_detail {
                self.label(
                    detail,
                    dx + 74.,
                    dy + 87.,
                    285.,
                    12.,
                    0x545454,
                    false,
                    false,
                )
            }
            self.button("确定", dx + 151., dy + 119., 82., true, false)
        }
    }

    /// Renders an authentic Windows XP chunked-block progress bar (or classic navy blocks)
    /// that animates cleanly between `progress_start` and `progress_end` within `clip`.
    #[allow(clippy::too_many_arguments)]
    fn xp_chunked_progress(
        &mut self,
        bx: f32,
        by: f32,
        bw: f32,
        bh: f32,
        start_p: f32,
        end_p: f32,
        vis_start: f32,
        vis_end: f32,
        clip: Option<NormRect>,
    ) {
        let classic = self.classic();
        // Outer recessed XP progress bar trough + continuous bar base
        self.l.push(Layer::ProgressBar {
            rect: rect(bx, by, bw, bh),
            track_color: rgb(0xf6f6f1),
            fill_color: rgb(if classic { 0x0a246a } else { 0x3dc436 }),
            border_color: Some(rgb(if classic { 0x808080 } else { 0x6f7f8c })),
            radius_px: if classic { 0. } else { 2.5 },
            progress_start: start_p,
            progress_end: end_p,
            clip_rect: clip,
            scroll_y_start: 0.,
            scroll_y_end: 0.,
            visible_start: vis_start,
            visible_end: vis_end,
        });
        // Overlay crisp white vertical chunk dividers + top glossy sheen so it reads as authentic XP green chunks!
        let step = 10.;
        let mut slits = String::new();
        let mut sx = 9.;
        while sx < bw - 2. {
            slits.push_str(&format!(
                r##"<rect x="{sx:.1}" y="1.5" width="2.2" height="{:.1}" fill="#f6f6f1"/>"##,
                bh - 3.
            ));
            sx += step;
        }
        let gloss = if classic {
            String::new()
        } else {
            format!(
                r##"<rect x="1.5" y="1.5" width="{:.1}" height="4" fill="#ffffff" opacity=".36"/>"##,
                bw - 3.
            )
        };
        let mut mask = ornament(
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {bw} {bh}" preserveAspectRatio="none">{gloss}{slits}</svg>"##
            ),
            rect(bx, by, bw, bh),
        );
        if let Layer::SvgInline {
            clip_rect,
            visible_start,
            visible_end,
            ..
        } = &mut mask
        {
            *clip_rect = clip;
            *visible_start = vis_start;
            *visible_end = vis_end;
        }
        self.l.push(mask);
    }

    /// Authentic Windows XP Picture and Fax Viewer (`Windows 图片和传真查看器`) chrome:
    /// Soft `#eef3fa` photo stage + iconic centered XP colored circular control toolbar at bottom.
    pub(super) fn picture_viewer(&mut self, win_rect: NormRect, img: Option<&Path>) {
        let (x, y, w, h) = px(win_rect);
        let stage_h = h - 84.;
        // Soft XP Viewer canvas
        self.fill(x + 5., y + 31., w - 10., stage_h, 0xeef3fa);
        self.fill(x + 5., y + 31., w - 10., 1., 0x9eb2cc);
        if let Some(img) = img {
            let pad_x = 22.;
            let pad_y = 16.;
            let img_w = (w - 10. - pad_x * 2.).max(60.);
            let img_h = (stage_h - pad_y * 2.).max(60.);
            self.shadow(
                x + 5. + pad_x,
                y + 31. + pad_y,
                img_w,
                img_h,
                0.,
                55,
                8.,
                2.,
            );
            self.fill(
                x + 5. + pad_x - 2.,
                y + 31. + pad_y - 2.,
                img_w + 4.,
                img_h + 4.,
                WHITE,
            );
            self.image(img, rect(x + 5. + pad_x, y + 31. + pad_y, img_w, img_h));
        }
        // Classic bottom control dock with iconic XP Picture & Fax Viewer circular buttons
        let bar_y = y + 31. + stage_h;
        let bar_h = h - 35. - stage_h;
        self.fill(x + 5., bar_y, w - 10., 1., 0xc8c5ba);
        self.fill(x + 5., bar_y + 1., w - 10., bar_h - 1., self.face());
        let dock_w = 340.0_f32.min(w - 30.);
        let dx = x + (w - dock_w) / 2.;
        let dy = bar_y + (bar_h - 28.) / 2.;
        self.svg(
            dx,
            dy,
            dock_w,
            28.,
            r##"<g stroke-linecap="round" stroke-linejoin="round">
  <circle cx="18" cy="14" r="10.5" fill="#4f88d6" stroke="#235096" stroke-width="1.2"/><path d="M21 9L14 14L21 19Z" fill="#fff"/>
  <circle cx="46" cy="14" r="10.5" fill="#4f88d6" stroke="#235096" stroke-width="1.2"/><path d="M43 9L50 14L43 19Z" fill="#fff"/>
  <line x1="66" y1="5" x2="66" y2="23" stroke="#b8b4a6" stroke-width="1"/>
  <rect x="76" y="5" width="18" height="18" rx="2.5" fill="#ffffff" stroke="#5b7ea8" stroke-width="1.2"/><path d="M80 14H90M85 9V19" stroke="#2c6eb8" stroke-width="1.8"/>
  <rect x="104" y="5" width="18" height="18" rx="2.5" fill="#ffffff" stroke="#5b7ea8" stroke-width="1.2"/><path d="M108 14H118" stroke="#2c6eb8" stroke-width="1.8"/>
  <rect x="132" y="5" width="18" height="18" rx="2.5" fill="#63b548" stroke="#2b7520" stroke-width="1.2"/><path d="M138 9L145 14L138 19Z" fill="#fff"/>
  <line x1="160" y1="5" x2="160" y2="23" stroke="#b8b4a6" stroke-width="1"/>
  <circle cx="178" cy="14" r="9.5" fill="#f3f7fc" stroke="#4d79b2" stroke-width="1.2"/><path d="M181 10A5 5 0 1 0 182 17" fill="none" stroke="#265da8" stroke-width="1.8"/><path d="M174 8L178 12L173 13Z" fill="#265da8"/>
  <circle cx="206" cy="14" r="9.5" fill="#f3f7fc" stroke="#4d79b2" stroke-width="1.2"/><path d="M203 10A5 5 0 1 1 202 17" fill="none" stroke="#265da8" stroke-width="1.8"/><path d="M210 8L206 12L211 13Z" fill="#265da8"/>
  <line x1="226" y1="5" x2="226" y2="23" stroke="#b8b4a6" stroke-width="1"/>
  <rect x="238" y="6" width="16" height="16" rx="2" fill="#e65038" stroke="#9e2412" stroke-width="1.2"/><path d="M242 10L250 18M250 10L242 18" stroke="#fff" stroke-width="2"/>
  <rect x="266" y="6" width="18" height="15" rx="2" fill="#d9e4f2" stroke="#5b7aa0" stroke-width="1.2"/><rect x="270" y="9" width="10" height="6" fill="#fff"/>
  <rect x="296" y="6" width="16" height="16" rx="2" fill="#467ec9" stroke="#1f4987" stroke-width="1.2"/><rect x="300" y="7" width="8" height="6" fill="#fff"/><rect x="299" y="15" width="10" height="6" fill="#dce9f9"/>
</g>"##,
        );
    }

    /// Authentic Windows XP Notepad (`记事本`) window with classic 5-item menu bar,
    /// crisp Songti plain-text lines, optional highlight band, and status bar.
    pub(super) fn notepad(&mut self) {
        let np = &self.s.notepad;
        let (x, y, w, h) = px(np.rect);
        // Classic Notepad menu bar
        self.text(
            "文件(F)   编辑(E)   格式(O)   查看(V)   帮助(H)",
            x + 12.,
            y + 33.,
            w - 24.,
        );
        self.fill(x + 5., y + 52., w - 10., 1., 0xc2bfb4);
        // White editor pane + vertical scrollbar
        let body_y = y + 53.;
        let body_h = h - 79.;
        self.field(x + 5., body_y, w - 10., body_h);
        self.scroll(x + w - 22., body_y + 1., body_h - 2., 0.12);
        let clip = Some(rect(x + 8., body_y + 2., w - 34., body_h - 4.));
        let total_lines = np.lines.len().max(1) as f32;
        for (i, line) in np.lines.iter().enumerate() {
            let ly = body_y + 10. + i as f32 * 23.;
            if ly + 20. > body_y + body_h - 4. {
                break;
            }
            let is_alert = np.alert_lines.contains(&i);
            let is_hi = np.highlight_line == Some(i) || np.highlight_lines.contains(&i);
            let vis_s = if np.typewriter {
                (0.05 + (i as f32 / total_lines) * 0.72).clamp(0.0, 0.85)
            } else {
                0.0
            };
            let tw_end = (vis_s + 0.72 / total_lines).clamp(vis_s + 0.04, 0.94);
            if is_alert {
                self.l.push(Layer::RoundedRect {
                    rect: rect(x + 9., ly - 2., w - 36., 21.),
                    radius_px: 2.0,
                    color: rgb(0xfee2e2),
                    gradient_end_color: None,
                    border_color: Some(rgb(0xdc2626)),
                    border_width: 0.9,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
            } else if is_hi {
                self.l.push(Layer::RoundedRect {
                    rect: rect(x + 9., ly - 2., w - 36., 21.),
                    radius_px: 0.0,
                    color: rgb(0xfff3b0),
                    gradient_end_color: None,
                    border_color: None,
                    border_width: 0.0,
                    shadow_color: None,
                    shadow_blur_px: 0.0,
                    shadow_offset_y: 0.0,
                    clip_rect: clip,
                    scroll_y_start: 0.0,
                    scroll_y_end: 0.0,
                    visible_start: vis_s,
                    visible_end: 1.0,
                });
            }
            let display_line = if np.cursor_line == Some(i) && !np.typewriter {
                format!("{line}|")
            } else {
                line.clone()
            };
            let mut row = simple_text(
                &display_line,
                rect(x + 14., ly, w - 44., 22.),
                13.5,
                if is_alert { rgb(0xb91c1c) } else { rgb(INK) },
                TextAlign::Left,
                is_hi || is_alert,
                None,
                Some(XP_FONT),
            );
            if let Layer::TextBox {
                clip_rect,
                visible_start,
                typewriter,
                ..
            } = &mut row
            {
                *clip_rect = clip;
                *visible_start = vis_s;
                if np.typewriter && !display_line.is_empty() {
                    *typewriter = Some(vstruc_core::TypewriterSpec {
                        start: vis_s,
                        end: tw_end,
                        show_cursor: i + 1 == np.lines.len() || np.cursor_line == Some(i),
                    });
                }
            }
            self.l.push(row);
        }
        // Bottom Notepad status bar
        let sb_y = y + h - 25.;
        self.fill(x + 5., sb_y, w - 10., 1., 0xc2bfb4);
        self.fill(x + 5., sb_y + 1., w - 10., 1., WHITE);
        let ln = np
            .cursor_line
            .or_else(|| np.alert_lines.first().copied())
            .or(np.highlight_line)
            .or_else(|| np.highlight_lines.first().copied())
            .map_or(np.lines.len().max(1), |i| i + 1);
        self.fill(x + w - 146., sb_y + 3., 1., 16., 0xa4a196);
        self.text(
            &format!("第 {ln} 行，第 1 列"),
            x + w - 138.,
            sb_y + 4.,
            120.,
        );
        self.svg(
            x + w - 21.,
            y + h - 21.,
            16.,
            16.,
            r##"<path d="M1 15L15 1M6 15L15 6M11 15L15 11" stroke="#88857a"/>"##,
        );
    }

    /// Authentic 2008 Storm Player (`暴风影音`) metallic navy-silver video/media player window.
    pub(super) fn player(&mut self) {
        let pl = &self.s.player;
        let (x, y, w, h) = px(pl.rect);
        // Sleek 2008 metallic charcoal/navy inner bezel
        self.fill(x + 5., y + 31., w - 10., h - 36., 0x1a2230);
        // Subtle 2008 player menu strip
        self.svg(
            x + 5.,
            y + 31.,
            w - 10.,
            22.,
            r##"<defs><linearGradient id="pm" x2="0" y2="1"><stop stop-color="#3c4c66"/><stop offset="1" stop-color="#222d3f"/></linearGradient></defs><rect width="100%" height="22" fill="url(#pm)"/>"##,
        );
        self.label(
            "文件(F)   播放(P)   画面(V)   声音(A)   工具(T)   帮助(H)",
            x + 12.,
            y + 35.,
            w - 24.,
            11.,
            0xdbe6f6,
            false,
            false,
        );
        // Widescreen dark video viewport
        let vp_y = y + 54.;
        let vp_h = (h - 142.).max(90.);
        let vp = rect(x + 9., vp_y, w - 18., vp_h);
        self.fill(x + 9., vp_y, w - 18., vp_h, 0x05070a);
        if let Some(vid) = &pl.video {
            self.l.push(Layer::Video {
                path: vid.clone(),
                rect: vp,
                fit: ImageFit::Contain,
                opacity: 1.,
                opacity_end: None,
                grayscale: false,
                contrast: 1.04,
                zoom_start: 1.,
                zoom_end: 1.,
                trim_start_sec: 0.,
                speed: 1.,
                loop_video: true,
                border_color: None,
                border_width: 0.,
                visible_start: 0.,
                visible_end: 1.,
            });
        } else if let Some(img) = &pl.media {
            self.image(img, vp);
        }
        // Bottom 2008 Storm Player metallic control deck
        let deck_y = vp_y + vp_h + 2.;
        let deck_h = h - 35. - (deck_y - y);
        self.svg(
            x + 5.,
            deck_y,
            w - 10.,
            deck_h,
            &format!(
                r##"<defs><linearGradient id="dk" x2="0" y2="1"><stop stop-color="#4e617d"/><stop offset=".12" stop-color="#324159"/><stop offset=".55" stop-color="#222d40"/><stop offset="1" stop-color="#141c29"/></linearGradient></defs><rect width="{}" height="{deck_h}" fill="url(#dk)"/>"##,
                w - 10.
            ),
        );
        // Glowing blue 2008 seek bar + metallic thumb
        let bar_x = x + 16.;
        let bar_w = w - 32.;
        let bar_y = deck_y + 12.;
        let p = pl.progress.clamp(0.0, 1.0);
        let fill_w = (bar_w * p).max(4.);
        self.svg(
            bar_x,
            bar_y,
            bar_w,
            12.,
            &format!(
                r##"<rect x="0" y="3" width="{bar_w}" height="6" rx="3" fill="#0f1622" stroke="#536885" stroke-width=".9"/><rect x="1" y="4" width="{fill_w}" height="4" rx="2" fill="#3ca4ff"/><circle cx="{fill_w}" cy="6" r="5" fill="#e6f2ff" stroke="#1e5fa6" stroke-width="1.4"/>"##
            ),
        );
        // Left: timecode + status badge; Center: metallic play/pause/stop/prev/next buttons; Right: volume slider
        self.label(
            &pl.timecode,
            x + 18.,
            deck_y + 34.,
            110.,
            12.,
            0x9fd0ff,
            false,
            false,
        );
        let cx = x + w / 2.;
        let play_icon = if pl.playing {
            r##"<rect x="52" y="10" width="4.5" height="14" rx="1" fill="#fff"/><rect x="60.5" y="10" width="4.5" height="14" rx="1" fill="#fff"/>"##
        } else {
            r##"<path d="M54 9L66 17L54 25Z" fill="#fff"/>"##
        };
        self.svg(
            cx - 60.,
            deck_y + 24.,
            120.,
            34.,
            &format!(
                r##"<defs><radialGradient id="pb"><stop offset="0" stop-color="#6ac0ff"/><stop offset=".65" stop-color="#2271cf"/><stop offset="1" stop-color="#113d7a"/></radialGradient></defs>
  <circle cx="22" cy="17" r="11" fill="#2d3b52" stroke="#6c82a3" stroke-width="1.1"/><path d="M25 12L18 17L25 22Z" fill="#dce8f8"/><rect x="16" y="12" width="2" height="10" fill="#dce8f8"/>
  <circle cx="58" cy="17" r="15.5" fill="url(#pb)" stroke="#9bd3ff" stroke-width="1.3"/>{play_icon}
  <circle cx="94" cy="17" r="11" fill="#2d3b52" stroke="#6c82a3" stroke-width="1.1"/><rect x="89" y="12" width="10" height="10" rx="1.2" fill="#dce8f8"/>"##
            ),
        );
        // Right volume bar
        self.art("sound", x + w - 108., deck_y + 31., 18.);
        self.svg(
            x + w - 84.,
            deck_y + 36.,
            66.,
            10.,
            r##"<rect x="0" y="3" width="64" height="4" rx="2" fill="#101826" stroke="#536885" stroke-width=".8"/><rect x="1" y="3.5" width="46" height="3" rx="1.5" fill="#52b6ff"/><circle cx="47" cy="5" r="3.8" fill="#e6f2ff" stroke="#2462a8" stroke-width="1"/>"##,
        );
    }

    pub(super) fn qq(
        &mut self,
        win_rect: NormRect,
        ime: Option<&ImeOverlayState>,
        track: Option<&InputTrack>,
    ) {
        let qq = &self.s.qq;
        let (x, y, w, h) = px(win_rect);
        self.svg(
            x + 5.,
            y + 31.,
            w - 10.,
            96.,
            r##"<defs><linearGradient id="q" x2="0" y2="1"><stop stop-color="#d8f0ff"/><stop offset=".38" stop-color="#add6f6"/><stop offset=".63" stop-color="#cce7fd"/><stop offset=".66" stop-color="#f2fbff"/><stop offset="1" stop-color="#d5ecfc"/></linearGradient></defs><rect width="100%" height="100%" fill="url(#q)"/>"##,
        );
        self.field(x + 14., y + 37., 50., 50.);
        self.l.push(ornament(
            avatar_svg(&qq.contact),
            rect(x + 17., y + 40., 44., 44.),
        ));
        self.label(
            &qq.contact,
            x + 75.,
            y + 41.,
            w - 155.,
            15.,
            0x103866,
            true,
            false,
        );
        // Iconic 2008 QQ level badges (sun + moon + star) on top-right of contact header
        self.svg(
            x + w - 70.,
            y + 42.,
            54.,
            16.,
            r##"<circle cx="10" cy="8" r="5" fill="#f7b32b" stroke="#c77910" stroke-width="1"/><path d="M26 3.5A4.8 4.8 0 1 0 26 12.5A3.4 3.4 0 1 1 26 3.5Z" fill="#f5b82e" stroke="#b9720e" stroke-width=".9"/><path d="M40 3L41.6 6.4L45.3 6.8L42.5 9.3L43.2 13L40 11.1L36.8 13L37.5 9.3L34.7 6.8L38.4 6.4Z" fill="#f7c844" stroke="#b9720e" stroke-width=".8"/>"##,
        );
        let typing_active = qq
            .typing_indicator
            .as_deref()
            .is_some_and(|s| !s.is_empty());
        let sig_text = if typing_active {
            qq.typing_indicator.as_deref().unwrap_or(&qq.signature)
        } else {
            &qq.signature
        };
        self.label(
            sig_text,
            x + 75.,
            y + 66.,
            w - 95.,
            12.,
            if typing_active { 0x0b57d0 } else { 0x45627e },
            typing_active,
            false,
        );
        for (i, (key, t)) in [
            ("mail", "短信"),
            ("camera", "视频"),
            ("voice", "语音"),
            ("send", "传文件"),
            ("friend", "邀请"),
        ]
        .into_iter()
        .enumerate()
        {
            let tx = x + 13. + i as f32 * 83.;
            if tx + 77. > x + w {
                break;
            }
            self.art(key, tx, y + 97., 25.);
            self.text(t, tx + 28., y + 103., 47.)
        }
        let top = y + 128.;
        let bottom = y + h - 153.;
        let tw = w - 58.;
        self.field(x + 8., top, w - 16., bottom - top);
        self.scroll(x + w - 26., top + 2., bottom - top - 4., 1.);
        let clip = Some(rect(x + 10., top + 2., w - 38., bottom - top - 4.));
        let mut entries = vec![];
        let mut total = 0.;
        for entry in &qq.entries {
            let height = match entry {
                QqEntry::Message {
                    text,
                    system_notice,
                    ..
                } => {
                    self.tc
                        .measure_text_bounds(text, tw - 15., 14.5, 1.38, Some(XP_FONT), false)
                        .1
                        + if system_notice.is_some() { 57. } else { 35. }
                }
                QqEntry::FileTransfer { .. } => 110.,
            };
            entries.push((entry, height));
            total += height;
        }
        let mut yy = (top + 9.).min(bottom - total - 6.);
        let left = x + 22.;
        for (entry, eh) in entries {
            if yy + eh < top {
                yy += eh;
                continue;
            }
            let first = self.l.len();
            let (sender, time, mine) = match entry {
                QqEntry::Message {
                    sender,
                    time,
                    is_self,
                    ..
                }
                | QqEntry::FileTransfer {
                    sender,
                    time,
                    is_self,
                    ..
                } => (sender, time, *is_self),
            };
            self.label(
                &format!("{sender}    {time}"),
                left,
                yy,
                tw,
                13.,
                if mine { 0x058131 } else { 0x154cbb },
                false,
                false,
            );
            match entry {
                QqEntry::Message {
                    text,
                    system_notice,
                    ..
                } => {
                    self.l.push(simple_text(
                        text,
                        rect(left + 11., yy + 21., tw - 15., eh - 20.),
                        14.5,
                        rgb(INK),
                        TextAlign::Left,
                        false,
                        None,
                        Some(XP_FONT),
                    ));
                    if let Some(t) = system_notice {
                        self.label(t, left, yy + eh - 27., tw, 12., 0x757575, false, true)
                    }
                }
                QqEntry::FileTransfer {
                    filename: name,
                    size_label,
                    progress_start,
                    progress_end,
                    status_text,
                    status_error,
                    animate,
                    ..
                } => {
                    self.art(file(name, false), left + 8., yy + 28., 48.);
                    let bx = left + 65.;
                    let bw = tw - 80.;
                    let name = filename(self.tc, name, bw - 92., 13.);
                    self.label(
                        &format!("{name}   ({size_label})"),
                        bx,
                        yy + 22.,
                        bw,
                        13.,
                        INK,
                        true,
                        false,
                    );
                    let moving = *animate && progress_start < progress_end;
                    let end = if moving { 0.83 } else { 0. };
                    if moving {
                        self.xp_chunked_progress(
                            bx,
                            yy + 46.,
                            bw,
                            15.,
                            *progress_start,
                            *progress_end,
                            0.,
                            end,
                            clip,
                        );
                    }
                    self.xp_chunked_progress(
                        bx,
                        yy + 46.,
                        bw,
                        15.,
                        *progress_end,
                        *progress_end,
                        end,
                        1.,
                        clip,
                    );
                    let busy = if mine {
                        "正在发送…"
                    } else {
                        "正在接收…"
                    };
                    let (status, ink) =
                        transfer_status(mine, *progress_end, *status_error, status_text.as_deref());
                    for (t, a, b, c) in
                        [(busy, 0., end - 0.00001, 0x23669b), (status, end, 1., ink)]
                    {
                        if b <= a {
                            continue;
                        }
                        let mut row = simple_text(
                            t,
                            rect(bx, yy + 66., bw, 22.),
                            12.,
                            rgb(c),
                            TextAlign::Left,
                            false,
                            None,
                            Some(XP_FONT),
                        );
                        if let Layer::TextBox {
                            visible_start,
                            visible_end,
                            ..
                        } = &mut row
                        {
                            *visible_start = a;
                            *visible_end = b;
                        }
                        self.l.push(row)
                    }
                }
            }
            for layer in &mut self.l[first..] {
                match layer {
                    Layer::TextBox { clip_rect, .. } | Layer::SvgInline { clip_rect, .. } => {
                        *clip_rect = clip
                    }
                    _ => {}
                }
            }
            yy += eh;
        }
        // QQ 2008 composer toolbar: classic "A" font icon + smiley + scissors + image + sound + send file
        self.label("A", x + 15., bottom + 5., 20., 14., 0x1e4e85, true, true);
        for (i, k) in ["smile", "cut", "photo", "sound", "send"]
            .iter()
            .enumerate()
        {
            self.art(k, x + 42. + i as f32 * 30., bottom + 4., 20.)
        }
        self.label(
            "消息记录",
            x + w - 82.,
            bottom + 7.,
            68.,
            12.,
            0x1f4874,
            false,
            true,
        );
        self.field(x + 8., bottom + 29., w - 16., 84.);
        let in_rect = qq_input_rect(self.s);
        let held_draft = self.s.qq_draft_overlay();
        let active_ime = ime.or(held_draft.as_ref());
        crate::widgets::qq_input(active_ime, track, in_rect, true, self.tc, self.l);

        // Bottom button bar: single 聊天记录(H) on left, 关闭(C) and split 发送(S) ▾ on right
        self.button("聊天记录(H)", x + 11., y + h - 33., 88., false, false);
        self.button("关闭(C)", x + w - 188., y + h - 33., 80., false, false);
        let sx = x + w - 102.;
        let sy = y + h - 33.;
        self.button("", sx, sy, 88., true, false);
        self.label("发送(S)", sx + 3., sy + 4., 66., 12., INK, false, true);
        // Classic QQ split-button vertical divider + dropdown chevron on right edge of 发送(S)
        self.fill(sx + 71., sy + 4., 1., 15., 0x8ea4be);
        self.svg(
            sx + 74.,
            sy + 9.,
            8.,
            6.,
            r##"<path d="M1 1H7L4 5Z" fill="#101522"/>"##,
        );
    }
}

fn transfer_status(mine: bool, end: f32, error: bool, label: Option<&str>) -> (&str, u32) {
    let complete = matches!(
        label,
        Some("已接收" | "已发送" | "已完成" | "传输完成" | "接收完成" | "发送完成")
    );
    if error {
        return (label.filter(|_| !complete).unwrap_or("传输失败"), 0xbd2424);
    }
    if end < 1. {
        return (
            label.filter(|_| !complete).unwrap_or(if mine {
                "正在发送…"
            } else {
                "正在接收…"
            }),
            0x23669b,
        );
    }
    (
        label.unwrap_or(if mine { "已发送" } else { "已接收" }),
        0x14743b,
    )
}

#[test]
fn incomplete_and_error_transfers_never_claim_success() {
    assert_eq!(
        transfer_status(false, 0.8, false, Some("已接收")).0,
        "正在接收…"
    );
    assert_eq!(
        transfer_status(false, 0.8, true, Some("已接收")).0,
        "传输失败"
    );
    assert_eq!(transfer_status(false, 1., false, None).0, "已接收");
}
