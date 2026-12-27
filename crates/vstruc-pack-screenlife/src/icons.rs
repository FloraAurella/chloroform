use crate::schema::WaveformMarker;

/// Fallback lightweight SVG XP wallpaper (used only if procedural raster cache fails).
pub const SVG_XP_BLISS_WALLPAPER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 1080">
<defs><linearGradient id="sky" x2="0" y2="1"><stop stop-color="#0941ad"/><stop offset=".62" stop-color="#bce3ff"/></linearGradient>
<linearGradient id="field" x2="0" y2="1"><stop stop-color="#99c437"/><stop offset=".55" stop-color="#589a10"/><stop offset="1" stop-color="#29580b"/></linearGradient>
<linearGradient id="mist" x2="0" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#c6d8f3"/></linearGradient>
<path id="cloud" fill="url(#mist)" d="M0 202Q6 144 105 150Q131 79 212 113C229 -40 432 -12 451 92Q526 58 568 125Q678 101 710 202Q382 260 0 202"/></defs>
<rect width="1920" height="1080" fill="url(#sky)"/><use href="#cloud" x="1180" y="142"/><use href="#cloud" transform="translate(70 239) scale(.73 .59)"/><use href="#cloud" transform="translate(620 412) scale(.88 .32)"/>
<path fill="#42648a" d="M0 670L975 694L1390 646L1434 653L1660 610L1760 616L1920 575V1080H0Z"/>
<path fill="#719b4c" d="M0 740Q1170 754 1920 655V1080H0Z"/><path fill="url(#field)" d="M0 564C777 448 1092 806 1920 741V1080H0Z"/>
<path fill="#c6ea4a" opacity=".18" d="M0 660C432 568 1170 890 1730 827C1260 930 411 638 0 742Z"/></svg>"##;

pub const SVG_GEMINI_SPARKLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 96 96">
  <defs>
    <radialGradient id="gAura" cx="50%" cy="50%" r="50%">
      <stop offset="0%" stop-color="#4E8EFF" stop-opacity="0.48"/>
      <stop offset="52%" stop-color="#3B6CF5" stop-opacity="0.16"/>
      <stop offset="100%" stop-color="#121214" stop-opacity="0"/>
    </radialGradient>
    <linearGradient id="gMain" x1="12%" y1="15%" x2="88%" y2="85%">
      <stop offset="0%" stop-color="#EA4335"/>
      <stop offset="28%" stop-color="#FBBC04"/>
      <stop offset="58%" stop-color="#4285F4"/>
      <stop offset="100%" stop-color="#38C6FF"/>
    </linearGradient>
    <radialGradient id="gBlueTop" cx="62%" cy="32%" r="62%">
      <stop offset="0%" stop-color="#7AE0FF" stop-opacity="0.95"/>
      <stop offset="45%" stop-color="#4285F4" stop-opacity="0.72"/>
      <stop offset="100%" stop-color="#4285F4" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="gWarmBot" cx="30%" cy="68%" r="55%">
      <stop offset="0%" stop-color="#FFCA28" stop-opacity="0.92"/>
      <stop offset="48%" stop-color="#EA4335" stop-opacity="0.58"/>
      <stop offset="100%" stop-color="#EA4335" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="gCore" cx="50%" cy="50%" r="36%">
      <stop offset="0%" stop-color="#FFFFFF" stop-opacity="0.92"/>
      <stop offset="60%" stop-color="#B9E2FF" stop-opacity="0.35"/>
      <stop offset="100%" stop-color="#4285F4" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <circle cx="48" cy="48" r="44" fill="url(#gAura)"/>
  <path d="M48,8 C50.5,31.5 64.5,45.5 88,48 C64.5,50.5 50.5,64.5 48,88 C45.5,64.5 31.5,50.5 8,48 C31.5,45.5 45.5,31.5 48,8 Z" fill="url(#gMain)"/>
  <path d="M48,8 C50.5,31.5 64.5,45.5 88,48 C64.5,50.5 50.5,64.5 48,88 C45.5,64.5 31.5,50.5 8,48 C31.5,45.5 45.5,31.5 48,8 Z" fill="url(#gBlueTop)"/>
  <path d="M48,8 C50.5,31.5 64.5,45.5 88,48 C64.5,50.5 50.5,64.5 48,88 C45.5,64.5 31.5,50.5 8,48 C31.5,45.5 45.5,31.5 48,8 Z" fill="url(#gWarmBot)"/>
  <path d="M48,18 C50,35 61,46 78,48 C61,50 50,61 48,78 C46,61 35,50 18,48 C35,46 46,35 48,18 Z" fill="url(#gCore)"/>
</svg>"##;

/// Compact Gemini 4-point sparkle for sidebar Agent pill, taskbar icon & thinking bar.
pub const SVG_GEMINI_SPARKLE_MINI: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <defs>
    <linearGradient id="gm" x1="10%" y1="15%" x2="90%" y2="85%">
      <stop offset="0%" stop-color="#8CC4FF"/>
      <stop offset="48%" stop-color="#4D8EFF"/>
      <stop offset="100%" stop-color="#A58CFF"/>
    </linearGradient>
  </defs>
  <path d="M16,2 C17.4,10.5 21.5,14.6 30,16 C21.5,17.4 17.4,21.5 16,30 C14.6,21.5 10.5,17.4 2,16 C10.5,14.6 14.6,10.5 16,2 Z" fill="url(#gm)"/>
</svg>"##;

/// Offset, feathered pools of indigo; no SVG filter or opaque outer edge.
pub const SVG_GEMINI_WELCOME_GLOW: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 800" preserveAspectRatio="none">
  <defs>
    <radialGradient id="base">
      <stop stop-color="#28368f" stop-opacity=".87"/>
      <stop offset=".47" stop-color="#213071" stop-opacity=".55"/>
      <stop offset=".78" stop-color="#19224f" stop-opacity=".22"/>
      <stop offset="1" stop-color="#152044" stop-opacity="0"/>
    </radialGradient>
    <radialGradient id="blue">
      <stop stop-color="#374dd5" stop-opacity=".49"/>
      <stop offset=".55" stop-color="#263fb4" stop-opacity=".23"/>
      <stop offset="1" stop-color="#172878" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <ellipse cx="500" cy="448" rx="498" ry="350" fill="url(#base)"/>
  <ellipse cx="426" cy="505" rx="355" ry="214" transform="rotate(16 426 505)" fill="url(#blue)"/>
  <ellipse cx="655" cy="399" rx="263" ry="151" transform="rotate(-27 655 399)" fill="url(#blue)"/>
</svg>"##;

// The compositor contains SVGs at their intrinsic aspect ratio, even with preserveAspectRatio="none".
pub fn gemini_top_scrim(width: f32, height: f32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}">
  <defs>
    <linearGradient id="ts" x2="0" y2="1">
      <stop stop-color="#0f0f0f"/>
      <stop offset=".63" stop-color="#0f0f0f" stop-opacity="1"/>
      <stop offset="1" stop-color="#0f0f0f" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="100%" height="100%" fill="url(#ts)"/>
</svg>"##
    )
}

pub const SVG_GEMINI_SEARCH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" stroke="#ededed" stroke-width="1.65" fill="none" stroke-linecap="round">
  <circle cx="10" cy="10" r="6.5"/><path d="M15 15l6 6"/>
</svg>"##;

pub const SVG_GEMINI_AGENT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M12 2Q13 11 22 12Q13 13 12 22Q11 13 2 12Q11 11 12 2Z" stroke="#f2f2f2" stroke-width="1.6" stroke-linejoin="round" fill="none"/>
</svg>"##;

pub const SVG_GEMINI_MORE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="#f2f2f2">
  <circle cx="5" cy="12" r="1.55"/><circle cx="12" cy="12" r="1.55"/><circle cx="19" cy="12" r="1.55"/>
</svg>"##;

pub const SVG_GEMINI_FILTER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M3 6H21M6 12H18M9 18H15" stroke="#ddd" stroke-linecap="round" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_PLUS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
  <path d="M12 3V21M3 12H21" stroke="#f1f1f1" stroke-linecap="round" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_DOWN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
  <path d="M3 6L8 11L13 6" stroke="#ddd" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.6" fill="none"/>
</svg>"##;

pub const SVG_GEMINI_SIDEBAR_TOGGLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="4" y="5" width="20" height="18" rx="3.5" fill="none" stroke="#ededed" stroke-width="1.8"/>
  <line x1="10.5" y1="5.5" x2="10.5" y2="22.5" stroke="#ededed" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_NEW_CHAT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <path d="M18.5,5.5 L22.5,9.5 L11.5,20.5 L6.5,21.5 L7.5,16.5 Z" fill="none" stroke="#ededed" stroke-width="1.8" stroke-linejoin="round"/>
  <line x1="15.8" y1="8.2" x2="19.8" y2="12.2" stroke="#ededed" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_LIBRARY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="5" y="5" width="7.5" height="7.5" rx="2" fill="none" stroke="#ededed" stroke-width="1.8"/>
  <rect x="15.5" y="5" width="7.5" height="7.5" rx="2" fill="none" stroke="#ededed" stroke-width="1.8"/>
  <rect x="5" y="15.5" width="7.5" height="7.5" rx="2" fill="none" stroke="#ededed" stroke-width="1.8"/>
  <rect x="15.5" y="15.5" width="7.5" height="7.5" rx="2" fill="none" stroke="#ededed" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_SCHEDULE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="14" cy="14" r="9.2" fill="none" stroke="#ededed" stroke-width="1.8"/>
  <path d="M14,8.8 L14,14.2 L18,16.4" fill="none" stroke="#ededed" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_GEMINI_CUSTOMIZE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <polygon points="14,4.2 22.5,9.1 22.5,18.9 14,23.8 5.5,18.9 5.5,9.1" fill="none" stroke="#ededed" stroke-width="1.8" stroke-linejoin="round"/>
  <circle cx="14" cy="14" r="3.2" fill="none" stroke="#ededed" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_GEAR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="14" cy="14" r="4.2" fill="none" stroke="#dedede" stroke-width="1.8"/>
  <path d="M11 5l1-2h4l1 2 2 1 2-.2 2 3-1 2 1 2 2 1-1 4-2 .5-2 2v2l-4 2-2-2-2 .2-2 1-3-2v-2l-2-2-2-1v-4l2-1 1-2-1-2 3-3 2 1Z" fill="none" stroke="#dedede" stroke-width="1.7" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_GEMINI_MIC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="10.2" y="4.5" width="7.6" height="12" rx="3.8" fill="none" stroke="#ededed" stroke-width="1.9"/>
  <path d="M7.2,13.5 C7.2,17.4 10.2,20.2 14,20.2 C17.8,20.2 20.8,17.4 20.8,13.5" fill="none" stroke="#ededed" stroke-width="1.9" stroke-linecap="round"/>
  <line x1="14" y1="20.2" x2="14" y2="23.8" stroke="#ededed" stroke-width="1.9" stroke-linecap="round"/>
</svg>"##;

pub const SVG_GEMINI_SEND_BLUE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <defs>
    <linearGradient id="sb" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#3E6CE8"/>
      <stop offset="100%" stop-color="#2548AE"/>
    </linearGradient>
  </defs>
  <circle cx="16" cy="16" r="14.5" fill="url(#sb)"/>
  <path d="M16,22.2 L16,10.2 M11.2,14.8 L16,9.8 L20.8,14.8" fill="none" stroke="#FFFFFF" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

/// Subtle `↩  ···` action pair to the right of Agent message bubbles (Screenshot 2).
pub const SVG_GEMINI_REPLY_ACTIONS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 24">
  <path d="M15,8 L9,13 L15,18 M10,13 L19,13 C22.5,13 24.5,15 24.5,18.2" fill="none" stroke="#6E727C" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="40" cy="13" r="1.8" fill="#6E727C"/>
  <circle cx="47" cy="13" r="1.8" fill="#6E727C"/>
  <circle cx="54" cy="13" r="1.8" fill="#6E727C"/>
</svg>"##;

pub const SVG_CHATGPT_MARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <g fill="none" stroke="#1F2329" stroke-width="4.2" stroke-linecap="round">
    <circle cx="32" cy="21" r="11"/>
    <circle cx="42" cy="27" r="11"/>
    <circle cx="42" cy="38" r="11"/>
    <circle cx="32" cy="43" r="11"/>
    <circle cx="22" cy="38" r="11"/>
    <circle cx="22" cy="27" r="11"/>
  </g>
</svg>"##;

pub const SVG_SEND_ARROW_DARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="14.5" fill="#1E2126"/>
  <path d="M16,22 L16,10 M11,14.5 L16,9.5 L21,14.5" fill="none" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

// ============================================================================
// 2. HIGH-DETAIL 2000s SKEUOMORPHIC WINDOWS XP DESKTOP & TASKBAR ICONS
// ============================================================================

/// Authentic 4-pane waving XP Start flag icon.
pub const SVG_XP_FLAG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
  <g transform="translate(2,3)">
    <path d="M3,8 Q10,4 17,7 L15,18 Q9,15 1,19 Z" fill="#F25022" stroke="#9B2608" stroke-width="0.9"/>
    <path d="M19,8 Q26,11 33,7 L31,18 Q24,22 17,19 Z" fill="#7FBA00" stroke="#3F6E00" stroke-width="0.9"/>
    <path d="M1,21 Q8,17 15,20 L13,31 Q7,28 0,32 Z" fill="#00A4EF" stroke="#005A9E" stroke-width="0.9"/>
    <path d="M17,21 Q24,24 31,20 L29,31 Q22,35 15,32 Z" fill="#FFB900" stroke="#9E6D00" stroke-width="0.9"/>
  </g>
</svg>"##;

pub const SVG_TRAY_SPEAKER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#fffed3"/><stop offset=".48" stop-color="#DCE9F8"/><stop offset="1" stop-color="#ce8834"/></linearGradient></defs>
  <polygon points="4,11 9,11 15,6 15,22 9,17 4,17" fill="url(#enamel)" stroke="#2D4A70" stroke-width="1.3" stroke-linejoin="round"/>
  <path d="M18.5,10.5 Q21.5,14 18.5,17.5" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M21.2,7.8 Q25.8,14 21.2,20.2" fill="none" stroke="#CFE5FF" stroke-width="1.6" stroke-linecap="round"/>
  <path d="M5 12H10L13 9V18" fill="none" stroke="#fff7b4" stroke-width="2"/>
</svg>"##;

pub const SVG_TRAY_NET: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#70d4ff"/><stop offset=".48" stop-color="#3288E8"/><stop offset="1" stop-color="#134189"/></linearGradient></defs>
  <rect x="3" y="4" width="12" height="10" rx="1.5" fill="url(#enamel)" stroke="#E4F0FF" stroke-width="1.3"/>
  <rect x="6" y="14" width="6" height="2" fill="#DCEAFF"/>
  <rect x="13" y="12" width="12" height="10" rx="1.5" fill="#46B8FF" stroke="#FFFFFF" stroke-width="1.3"/>
  <rect x="16" y="22" width="6" height="2" fill="#DCEAFF"/>
  <path stroke="#123a61" d="M4 5H14M14 13H24"/><path d="M5 10L9 7M15 18L20 15" stroke="#bdfaff" stroke-width="2"/><circle cx="24" cy="21" r="1.6" fill="#bfff6c"/>
</svg>"##;

pub const SVG_ICON_FOLDER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="fb" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFE680"/>
      <stop offset="50%" stop-color="#F2BA3B"/>
      <stop offset="100%" stop-color="#C98312"/>
    </linearGradient>
    <linearGradient id="ff" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFF2A8"/>
      <stop offset="35%" stop-color="#FAD058"/>
      <stop offset="100%" stop-color="#DF9A1D"/>
    </linearGradient>
  </defs>
  <ellipse cx="33" cy="56" rx="24" ry="4" fill="#000000" opacity="0.28"/>
  <path d="M7,16 C7,12.5 9.5,10 13,10 L25,10 L30,16 L53,16 C56,16 58,18 58,21 L58,49 C58,52 56,54 53,54 L12,54 C9,54 7,52 7,49 Z" fill="url(#fb)" stroke="#8F5A08" stroke-width="1.6"/>
  <path d="M11,18 L51,18 L51,26 L11,26 Z" fill="#FFFFFF" opacity="0.72"/>
  <path d="M6,23 C6,21 7.8,20 10,20 L56,20 C58.2,20 59.5,21.5 59,23.8 L56,51 C55.6,53 54,54 52,54 L11,54 C8.8,54 7.5,52.8 7.2,50.8 Z" fill="url(#ff)" stroke="#9A620C" stroke-width="1.6"/>
  <path d="M9,22 L56,22 L55.5,27 L9.5,27 Z" fill="#FFFBE0" opacity="0.62"/>
  <path fill="#fff" opacity=".35" d="M6 25H56L55 28L9 37Z"/><path fill="#c57b14" d="M39 45H55V48H39Z"/>
</svg>"##;

pub const SVG_ICON_MY_COMPUTER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="mcCase" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#F6F9FD"/>
      <stop offset="55%" stop-color="#CFDCEB"/>
      <stop offset="100%" stop-color="#96ACC8"/>
    </linearGradient>
    <linearGradient id="mcScr" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#1E66D0"/>
      <stop offset="55%" stop-color="#489AF2"/>
      <stop offset="100%" stop-color="#76C2FF"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="57" rx="23" ry="3.8" fill="#000000" opacity="0.30"/>
  <rect x="7" y="7" width="50" height="37" rx="5" fill="url(#mcCase)" stroke="#486182" stroke-width="1.8"/>
  <rect x="12" y="12" width="40" height="27" rx="2.5" fill="url(#mcScr)" stroke="#1E4678" stroke-width="1.4"/>
  <path d="M12,30 Q26,23 52,33 L52,39 L12,39 Z" fill="#5CB632"/>
  <path d="M13,13 L40,13 L25,27 L13,27 Z" fill="#FFFFFF" opacity="0.18"/>
  <rect x="26" y="44" width="12" height="6" fill="#9BB0CC" stroke="#486182" stroke-width="1.5"/>
  <rect x="14" y="49" width="36" height="6.5" rx="2.5" fill="url(#mcCase)" stroke="#486182" stroke-width="1.6"/>
  <circle cx="45" cy="52.2" r="1.4" fill="#3AC44E"/>
  <path fill="white" opacity=".25" d="M12 11H49L13 31Z"/><path stroke="#52758d" stroke-width="1.6" d="M14 45H33M14 48H30"/><circle cx="46" cy="46" r="1.8" fill="#bbff72"/>
</svg>"##;

pub const SVG_ICON_RECYCLE_BIN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="rbGlass" x1="0" y1="0" x2="1" y2="0">
      <stop offset="0%" stop-color="#BBD6EE"/>
      <stop offset="32%" stop-color="#EDF6FF"/>
      <stop offset="72%" stop-color="#C8DFF2"/>
      <stop offset="100%" stop-color="#8EB2D4"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="57" rx="18" ry="3.5" fill="#000000" opacity="0.28"/>
  <polygon points="13,15 51,15 45,55 19,55" fill="url(#rbGlass)" stroke="#4E6D8E" stroke-width="1.8"/>
  <ellipse cx="32" cy="15" rx="19" ry="5.5" fill="#F2F8FF" stroke="#4E6D8E" stroke-width="1.8"/>
  <ellipse cx="32" cy="15" rx="15" ry="3.4" fill="#9DBBD8"/>
  <g stroke="#2C9B48" stroke-width="2.6" fill="none" stroke-linecap="round">
    <path d="M25,31 L32,25 L39,31"/>
    <path d="M39,38 L32,45 L25,38"/>
  </g>
  <line x1="23" y1="21" x2="25" y2="51" stroke="#FFFFFF" stroke-width="1.5" opacity="0.7"/>
  <line x1="41" y1="21" x2="39" y2="51" stroke="#688EB5" stroke-width="1.4" opacity="0.6"/>
  <path stroke="white" opacity=".8" stroke-width="2" d="M18 18L23 50M22 18L25 39"/><path stroke="#517793" d="M22 51Q32 54 42 51" fill="none"/>
</svg>"##;

pub const SVG_ICON_IE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <radialGradient id="ieGlobe" cx="38%" cy="30%" r="68%">
      <stop offset="0%" stop-color="#76D2FF"/>
      <stop offset="48%" stop-color="#2286E8"/>
      <stop offset="100%" stop-color="#0E4A96"/>
    </radialGradient>
    <linearGradient id="ieGold" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#FFF08A"/>
      <stop offset="50%" stop-color="#FFCA28"/>
      <stop offset="100%" stop-color="#D48806"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="57" rx="19" ry="3.5" fill="#000000" opacity="0.28"/>
  <circle cx="32" cy="31" r="22" fill="url(#ieGlobe)" stroke="#0C4284" stroke-width="1.6"/>
  <path d="M20,33 C20,22 26,17 34,17 C42,17 47,23 47,32 L26,32 C27,37 31,40 36,40 C40,40 43,38 45,35.5 L48,40.5 C44,44.5 39,47 33.5,47 C25,47 20,41 20,33 Z" fill="#FFFFFF"/>
  <ellipse cx="32" cy="31" rx="28" ry="10.5" transform="rotate(-28 32 31)" fill="none" stroke="url(#ieGold)" stroke-width="4.8"/>
  <!-- Shortcut badge -->
  <rect x="4" y="42" width="16" height="16" rx="2" fill="#FFFFFF" stroke="#4D6178" stroke-width="1.3"/>
  <path d="M8,54 C8,49 11,47 16,47 M13,44 L16.5,47 L13,50" fill="none" stroke="#1858C8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M17 18Q28 4 43 14" stroke="#e3faff" stroke-width="2" opacity=".75" fill="none"/>
</svg>"##;

pub const SVG_ICON_QQ: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <radialGradient id="qqBody" cx="38%" cy="32%" r="68%">
      <stop offset="0%" stop-color="#4A5464"/>
      <stop offset="48%" stop-color="#1A2029"/>
      <stop offset="100%" stop-color="#0B0E14"/>
    </radialGradient>
    <linearGradient id="qqScarf" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#FF4C3B"/>
      <stop offset="100%" stop-color="#B81414"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="58" rx="18" ry="3.4" fill="#000000" opacity="0.28"/>
  <ellipse cx="32" cy="37" rx="19" ry="20.5" fill="url(#qqBody)"/>
  <ellipse cx="32" cy="40.5" rx="12.5" ry="14" fill="#F8FAFC"/>
  <circle cx="32" cy="21" r="14.2" fill="url(#qqBody)"/>
  <ellipse cx="27" cy="19.5" rx="3.4" ry="4.5" fill="#FFFFFF"/>
  <ellipse cx="37" cy="19.5" rx="3.4" ry="4.5" fill="#FFFFFF"/>
  <circle cx="28" cy="19.8" r="1.7" fill="#101216"/>
  <circle cx="36" cy="19.8" r="1.7" fill="#101216"/>
  <circle cx="28.6" cy="18.6" r="0.7" fill="#FFFFFF"/>
  <circle cx="36.6" cy="18.6" r="0.7" fill="#FFFFFF"/>
  <ellipse cx="32" cy="25.2" rx="7.2" ry="3.2" fill="#FBA819"/>
  <path d="M17.5,27.8 Q32,34.5 46.5,27.8 L46.5,33.2 Q32,39.5 17.5,33.2 Z" fill="url(#qqScarf)"/>
  <path d="M39.5,31 L45,42.5 L39,43.5 L35.5,33 Z" fill="#C41919"/>
  <ellipse cx="23" cy="55.5" rx="7.2" ry="3.2" fill="#FBA819"/>
  <ellipse cx="41" cy="55.5" rx="7.2" ry="3.2" fill="#FBA819"/>
  <path stroke="#fff" opacity=".4" d="M20 15Q26 7 36 10" stroke-width="2" fill="none"/>
</svg>"##;

pub const SVG_ICON_QQ_SHORTCUT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <radialGradient id="qqB2" cx="38%" cy="32%" r="68%">
      <stop offset="0%" stop-color="#4A5464"/>
      <stop offset="48%" stop-color="#1A2029"/>
      <stop offset="100%" stop-color="#0B0E14"/>
    </radialGradient>
  </defs>
  <ellipse cx="32" cy="58" rx="18" ry="3.4" fill="#000000" opacity="0.28"/>
  <ellipse cx="32" cy="37" rx="19" ry="20.5" fill="url(#qqB2)"/>
  <ellipse cx="32" cy="40.5" rx="12.5" ry="14" fill="#F8FAFC"/>
  <circle cx="32" cy="21" r="14.2" fill="url(#qqB2)"/>
  <ellipse cx="27" cy="19.5" rx="3.4" ry="4.5" fill="#FFFFFF"/>
  <ellipse cx="37" cy="19.5" rx="3.4" ry="4.5" fill="#FFFFFF"/>
  <circle cx="28" cy="19.8" r="1.7" fill="#101216"/>
  <circle cx="36" cy="19.8" r="1.7" fill="#101216"/>
  <ellipse cx="32" cy="25.2" rx="7.2" ry="3.2" fill="#FBA819"/>
  <path d="M17.5,27.8 Q32,34.5 46.5,27.8 L46.5,33.2 Q32,39.5 17.5,33.2 Z" fill="#E32B2B"/>
  <path d="M39.5,31 L45,42.5 L39,43.5 L35.5,33 Z" fill="#C41919"/>
  <ellipse cx="23" cy="55.5" rx="7.2" ry="3.2" fill="#FBA819"/>
  <ellipse cx="41" cy="55.5" rx="7.2" ry="3.2" fill="#FBA819"/>
  <rect x="4" y="42" width="16" height="16" rx="2" fill="#FFFFFF" stroke="#4D6178" stroke-width="1.3"/>
  <path d="M8,54 C8,49 11,47 16,47 M13,44 L16.5,47 L13,50" fill="none" stroke="#1858C8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
  <path stroke="#fff" opacity=".4" d="M20 15Q26 7 36 10" stroke-width="2" fill="none"/>
</svg>"##;

pub const SVG_ICON_MEDIA_PLAYER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <radialGradient id="mpOrb" cx="35%" cy="28%" r="72%">
      <stop offset="0%" stop-color="#86D4FF"/>
      <stop offset="48%" stop-color="#227CE2"/>
      <stop offset="100%" stop-color="#0E3F8C"/>
    </radialGradient>
    <linearGradient id="mpRing" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#FF9A2E"/>
      <stop offset="100%" stop-color="#E85A14"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="57" rx="19" ry="3.5" fill="#000000" opacity="0.28"/>
  <circle cx="32" cy="31" r="23" fill="url(#mpOrb)" stroke="#0D3C82" stroke-width="1.6"/>
  <path d="M16,17 A21,21 0 0,1 48,17" fill="none" stroke="url(#mpRing)" stroke-width="4.2" stroke-linecap="round"/>
  <polygon points="27,20 45,31 27,42" fill="#FFFFFF"/>
  <rect x="4" y="42" width="16" height="16" rx="2" fill="#FFFFFF" stroke="#4D6178" stroke-width="1.3"/>
  <path d="M8,54 C8,49 11,47 16,47 M13,44 L16.5,47 L13,50" fill="none" stroke="#1858C8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
  <path stroke="#dfffff" stroke-width="2" d="M15 20Q24 8 41 13" fill="none"/>
</svg>"##;

pub const SVG_ICON_WORD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="wdPaper" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF"/>
      <stop offset="100%" stop-color="#DCE8F8"/>
    </linearGradient>
    <linearGradient id="wdTop" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#3B82DC"/>
      <stop offset="100%" stop-color="#1B52A4"/>
    </linearGradient>
  </defs>
  <ellipse cx="32" cy="57" rx="19" ry="3.5" fill="#000000" opacity="0.26"/>
  <rect x="12" y="6" width="40" height="50" rx="3" fill="url(#wdPaper)" stroke="#486894" stroke-width="1.7"/>
  <rect x="12" y="6" width="40" height="12" rx="2.5" fill="url(#wdTop)"/>
  <path d="M17,24 L22,46 L27.5,30 L33,46 L38,24" fill="none" stroke="#1C56A8" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>
  <line x1="41" y1="27" x2="48" y2="27" stroke="#85A2C6" stroke-width="2.4"/>
  <line x1="41" y1="34" x2="48" y2="34" stroke="#85A2C6" stroke-width="2.4"/>
  <line x1="41" y1="41" x2="48" y2="41" stroke="#85A2C6" stroke-width="2.4"/>
  <rect x="4" y="42" width="16" height="16" rx="2" fill="#FFFFFF" stroke="#4D6178" stroke-width="1.3"/>
  <path d="M8,54 C8,49 11,47 16,47 M13,44 L16.5,47 L13,50" fill="none" stroke="#1858C8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
  <path stroke="#89bcec" stroke-width="2" d="M21 10H48M40 44H51M40 48H51"/>
</svg>"##;

pub const SVG_ICON_FETION: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
  <defs>
    <radialGradient id="ftg" cx="35%" cy="28%" r="70%">
      <stop offset="0%" stop-color="#84E86C"/>
      <stop offset="55%" stop-color="#30B848"/>
      <stop offset="100%" stop-color="#197E2E"/>
    </radialGradient>
  </defs>
  <circle cx="20" cy="20" r="17" fill="url(#ftg)" stroke="#166E28" stroke-width="1.4"/>
  <path d="M11,17 C11,13 15,10.5 20,10.5 C25,10.5 29,13 29,17 C29,21 25,23.5 20,23.5 L16,23.5 L12,27 L13.2,22.8 C11.8,21.4 11,19.4 11,17 Z" fill="#FFFFFF"/>
</svg>"##;

pub const SVG_ICON_TERMINAL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <rect x="3" y="5" width="26" height="22" rx="2.5" fill="#181B22" stroke="#90A8C8" stroke-width="1.6"/>
  <rect x="3" y="5" width="26" height="5" rx="1.5" fill="#2A6CD4"/>
  <path d="M8,15 L12,18 L8,21 M14,21 L20,21" fill="none" stroke="#A6E6B2" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/>
  <path stroke="white" stroke-width="2" d="M21 8H23M25 8H27"/><path stroke="#56829a" d="M7 24H24"/>
</svg>"##;

// ============================================================================
// 3. QQ 2008 & IE6 TOOLBAR SKEUOMORPHIC SVG ICONS (ZERO MISSING EMOJIS!)
// ============================================================================

pub const SVG_QQ_SMS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#fffcd1"/><stop offset=".48" stop-color="#FFE68A"/><stop offset="1" stop-color="#e8a426"/></linearGradient></defs>
  <rect x="3" y="6" width="22" height="16" rx="2.5" fill="url(#enamel)" stroke="#B27B16" stroke-width="1.5"/>
  <polyline points="4,7 14,15 24,7" fill="none" stroke="#B27B16" stroke-width="1.6"/>
  <path d="M4 20L10 14M24 20L18 14" stroke="#be8123"/><path d="M4 8L14 16L24 8" stroke="white" fill="none"/>
</svg>"##;

pub const SVG_QQ_VIDEO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#f2fdff"/><stop offset=".48" stop-color="#4BA2F2"/><stop offset="1" stop-color="#1a4e99"/></linearGradient></defs>
  <rect x="3" y="7" width="16" height="14" rx="2.5" fill="url(#enamel)" stroke="#1E5CA8" stroke-width="1.5"/>
  <polygon points="19,11 25,8 25,20 19,17" fill="#3284D8" stroke="#1E5CA8" stroke-width="1.4" stroke-linejoin="round"/>
  <circle cx="11" cy="14" r="5" fill="#174788" stroke="#c0eaff"/><circle cx="10" cy="13" r="2" fill="#8decff"/><circle cx="5" cy="9" r="1.4" fill="#f74c20"/>
</svg>"##;

pub const SVG_QQ_VOICE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#e3ffae"/><stop offset=".48" stop-color="#62B854"/><stop offset="1" stop-color="#278132"/></linearGradient></defs>
  <rect x="10" y="4" width="8" height="12" rx="4" fill="url(#enamel)" stroke="#286E22" stroke-width="1.5"/>
  <path d="M7,13 C7,17 10,20 14,20 C18,20 21,17 21,13 M14,20 L14,24 M10,24 L18,24" fill="none" stroke="#286E22" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M11 8H15M11 11H15M11 14H15" stroke="#28542d"/><path stroke="white" d="M16 7V12"/>
</svg>"##;

pub const SVG_QQ_SENDFILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#fffcd2"/><stop offset=".48" stop-color="#FFD966"/><stop offset="1" stop-color="#f3980d"/></linearGradient></defs>
  <path d="M3,8 L11,8 L13,11 L24,11 L24,22 L3,22 Z" fill="url(#enamel)" stroke="#A67414" stroke-width="1.4"/>
  <path d="M14,18 L14,10 M10.5,13 L14,9.5 L17.5,13" fill="none" stroke="#1D6AD6" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>
  <path fill="#1c69cb" stroke="white" d="M12 17V10H8L14 3L21 10H17V17Z"/>
</svg>"##;

pub const SVG_QQ_INVITE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#d9f4ff"/><stop offset=".48" stop-color="#5CA8F2"/><stop offset="1" stop-color="#2664be"/></linearGradient></defs>
  <circle cx="11" cy="10" r="4" fill="url(#enamel)" stroke="#22589C" stroke-width="1.4"/>
  <path d="M4,22 C5,17 8,15 11,15 C14,15 17,17 18,22 Z" fill="url(#enamel)" stroke="#22589C" stroke-width="1.4"/>
  <path d="M21,11 L21,19 M17,15 L25,15" stroke="#2DA448" stroke-width="2.4" stroke-linecap="round"/>
  <path d="M7 17L11 22L15 17L11 16Z" fill="white"/><path d="M21 10V20M16 15H26" stroke="#197f1c" stroke-width="3"/>
</svg>"##;

pub const SVG_QQ_SMILEY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs>
    <radialGradient id="qs" cx="35%" cy="30%" r="70%">
      <stop offset="0%" stop-color="#FFF282"/>
      <stop offset="65%" stop-color="#FFCA28"/>
      <stop offset="100%" stop-color="#D99008"/>
    </radialGradient>
  </defs>
  <circle cx="14" cy="14" r="11" fill="url(#qs)" stroke="#9C6504" stroke-width="1.4"/>
  <circle cx="10.2" cy="11.2" r="1.5" fill="#4A2E04"/>
  <circle cx="17.8" cy="11.2" r="1.5" fill="#4A2E04"/>
  <path d="M9.2,16.5 Q14,21 18.8,16.5" fill="none" stroke="#4A2E04" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M6 10Q9 4 16 5" stroke="white" opacity=".8" stroke-width="2" fill="none"/>
</svg>"##;

pub const SVG_QQ_SCISSORS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="8.5" cy="19.5" r="3.4" fill="none" stroke="#2C62A8" stroke-width="1.8"/>
  <circle cx="19.5" cy="19.5" r="3.4" fill="none" stroke="#2C62A8" stroke-width="1.8"/>
  <line x1="10.5" y1="16.8" x2="20" y2="5.5" stroke="#4C5868" stroke-width="2" stroke-linecap="round"/>
  <line x1="17.5" y1="16.8" x2="8" y2="5.5" stroke="#4C5868" stroke-width="2" stroke-linecap="round"/>
  <circle cx="14" cy="12" r="2" fill="#ffc337"/><circle cx="8.5" cy="19.5" r="4" fill="none" stroke="#d64d22" stroke-width="2.5"/>
</svg>"##;

pub const SVG_QQ_IMAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#51acf4"/><stop offset=".48" stop-color="#EBF5FF"/><stop offset="1" stop-color="#fffbcb"/></linearGradient></defs>
  <rect x="3" y="5" width="22" height="18" rx="2" fill="url(#enamel)" stroke="#4A7CB4" stroke-width="1.5"/>
  <circle cx="9.5" cy="10.5" r="2.2" fill="#FFB830"/>
  <polygon points="4.5,21.5 11,13.5 16,18 19.5,14.5 23.5,21.5" fill="#52A84A"/>
  <path d="M5 20L11 13L15 17L19 15L23 21Z" fill="#6bb02c"/><path stroke="white" d="M5 7H21"/>
</svg>"##;

pub const SVG_QQ_NUDGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#e8f7ff"/><stop offset=".48" stop-color="#6BB6FF"/><stop offset="1" stop-color="#2659b0"/></linearGradient></defs>
  <rect x="8" y="6" width="12" height="16" rx="2" fill="url(#enamel)" stroke="#225A9E" stroke-width="1.5"/>
  <path d="M4,10 L4,18 M24,10 L24,18" stroke="#D96B27" stroke-width="2" stroke-linecap="round"/>
  <path d="M6 7Q0 14 6 21M22 7Q28 14 22 21" stroke="#ef7e1a" fill="none" stroke-width="2"/><path stroke="white" d="M10 9H18M13 19H15"/>
</svg>"##;

pub const SVG_IE_BACK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs>
    <radialGradient id="ieb" cx="35%" cy="28%" r="70%">
      <stop offset="0%" stop-color="#8EE874"/>
      <stop offset="55%" stop-color="#3CB43A"/>
      <stop offset="100%" stop-color="#1E7A1E"/>
    </radialGradient>
  </defs>
  <circle cx="14" cy="14" r="11.5" fill="url(#ieb)" stroke="#166016" stroke-width="1.4"/>
  <path d="M18.5,14 L9.5,14 M13.5,9.5 L9,14 L13.5,18.5" fill="none" stroke="#FFFFFF" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M6 9Q11 2 19 6" fill="none" stroke="#fff" stroke-width="1.7"/>
</svg>"##;

pub const SVG_IE_FORWARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#e0eee7"/><stop offset=".48" stop-color="#C4D4C4"/><stop offset="1" stop-color="#668683"/></linearGradient></defs>
  <circle cx="14" cy="14" r="11.5" fill="url(#enamel)" stroke="#8A9C8A" stroke-width="1.4"/>
  <path d="M9.5,14 L18.5,14 M14.5,9.5 L19,14 L14.5,18.5" fill="none" stroke="#F4F8F4" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
  <path d="M5 11Q11 1 20 7" stroke="white" fill="none"/>
</svg>"##;

pub const SVG_IE_REFRESH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <path d="M21,11 A8,8 0 1,0 21.5,16.5" fill="none" stroke="#2D9642" stroke-width="2.4" stroke-linecap="round"/>
  <polygon points="22,6 23,13 16,12" fill="#2D9642"/>
  <path fill="#2872c4" d="M4 14L12 17L5 22Z"/>
</svg>"##;

pub const SVG_IE_HOME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <defs><linearGradient id="enamel" x2=".2" y2="1"><stop stop-color="#ffca6c"/><stop offset=".48" stop-color="#3B7CD4"/><stop offset="1" stop-color="#a63919"/></linearGradient></defs>
  <polygon points="14,5 24,13 21,13 21,23 7,23 7,13 4,13" fill="#E8D8A8" stroke="#5A6E8C" stroke-width="1.5" stroke-linejoin="round"/>
  <polygon points="14,5 24,13 4,13" fill="url(#enamel)" stroke="#1E4C94" stroke-width="1.3"/>
  <rect x="12" y="16" width="4" height="7" fill="#9E6A38"/>
  <path d="M9 15H11V18H9ZM18 15H20V18H18Z" fill="#447bc4"/>
</svg>"##;

pub const SVG_CHECK_GREEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="12.5" fill="#2CA85A"/>
  <path d="M10,16.5 L14.2,20.8 L22.2,11.6" fill="none" stroke="#FFFFFF" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_TOOL_RUNNING: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="11.5" fill="none" stroke="#2D3D5C" stroke-width="2.8"/>
  <path d="M16,4.5 A11.5,11.5 0 0,1 27.5,16" fill="none" stroke="#60A5FA" stroke-width="3.0" stroke-linecap="round"/>
  <circle cx="16" cy="16" r="3.2" fill="#93C5FD"/>
</svg>"##;

pub const SVG_AGENT_TYPING_DOTS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 56 24">
  <circle cx="14" cy="12" r="3.4" fill="#8B96AC"/>
  <circle cx="28" cy="12" r="3.4" fill="#B5C0D4"/>
  <circle cx="42" cy="12" r="3.4" fill="#6F7A8F"/>
</svg>"##;

pub const SVG_ALERT_RED: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="12.5" fill="#E53935"/>
  <line x1="16" y1="8.8" x2="16" y2="18.2" stroke="#FFFFFF" stroke-width="2.8" stroke-linecap="round"/>
  <circle cx="16" cy="22.8" r="1.8" fill="#FFFFFF"/>
</svg>"##;

pub const SVG_WAVE_BADGE_DARK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="14" fill="#23304A"/>
  <g stroke="#7CB4FF" stroke-width="2.3" stroke-linecap="round">
    <line x1="8" y1="13" x2="8" y2="19"/>
    <line x1="12" y1="9.5" x2="12" y2="22.5"/>
    <line x1="16" y1="7" x2="16" y2="25"/>
    <line x1="20" y1="10" x2="20" y2="22"/>
    <line x1="24" y1="13" x2="24" y2="19"/>
  </g>
</svg>"##;

pub const SVG_WAVE_BADGE_LIGHT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="14" fill="#E8EEF6"/>
  <g stroke="#4B6688" stroke-width="2.3" stroke-linecap="round">
    <line x1="8" y1="13" x2="8" y2="19"/>
    <line x1="12" y1="9.5" x2="12" y2="22.5"/>
    <line x1="16" y1="7" x2="16" y2="25"/>
    <line x1="20" y1="10" x2="20" y2="22"/>
    <line x1="24" y1="13" x2="24" y2="19"/>
  </g>
</svg>"##;

// A common folded-paper silhouette keeps the extension glyph legible at tray size.
macro_rules! file_icon {
    ($glyph:literal) => {concat!(r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><defs><linearGradient id="paper" x2=".35" y2="1"><stop stop-color="#fff"/><stop offset="1" stop-color="#c3d9eb"/></linearGradient></defs>
    <path fill="#274c72" opacity=".25" d="M11 5H40L56 21V63H11Z"/><path fill="url(#paper)" stroke="#527493" stroke-width="2" d="M8 2H39L53 16V60H8Z"/><path fill="#90b2d4" stroke="#527493" d="M39 2V16H53Z"/><path stroke="white" fill="none" d="M10 58V4H37"/>"##,$glyph,"</svg>")};
}
const PHOTO: &str = file_icon!(
    r##"<rect x="13" y="21" width="36" height="30" rx="2" fill="#479cea" stroke="#fff" stroke-width="2"/><circle cx="23" cy="30" r="5" fill="#ffde56"/><path fill="#6ba137" d="M13 44L26 35L33 42L41 30L49 41V51H13Z"/>"##
);
const AUDIO: &str = file_icon!(
    r##"<path fill="#6644b6" d="M23 22L44 16V44C44 53 29 54 29 47Q29 41 40 41V25L27 29V48C27 57 12 57 12 51Q12 45 23 45Z"/><path stroke="#b49bf5" stroke-width="2" d="M25 24L42 19"/>"##
);
const VIDEO: &str = file_icon!(
    r##"<rect x="12" y="20" width="38" height="34" rx="3" fill="#243b57"/><path stroke="#fff" stroke-width="3" stroke-dasharray="4 3" d="M15 24H48M15 50H48"/><path fill="#ffb41b" d="M25 28L41 37L25 46Z"/>"##
);
const ARCHIVE: &str = file_icon!(
    r##"<path fill="#efae27" stroke="#a47710" d="M14 20H48V52H14Z"/><path stroke="#fff0a7" stroke-width="4" d="M16 24H46"/><path stroke="#594b38" stroke-width="10" d="M30 20V52"/><path stroke="white" stroke-width="5" stroke-dasharray="2 2" d="M30 20V47"/><rect x="26" y="32" width="8" height="12" rx="2" fill="#ccc" stroke="#584637" stroke-width="2"/>"##
);
const TEXT: &str = file_icon!(
    r##"<path stroke="#326fb2" stroke-width="4" d="M15 21H38"/><path stroke="#465975" stroke-width="2.8" d="M15 29H46M15 35H46M15 41H46M15 47H34"/>"##
);
const UNKNOWN: &str = file_icon!(
    r##"<path d="M21 29C21 16 44 17 40 30Q39 34 31 39V43M31 49V52" stroke="#607993" stroke-width="6" fill="none"/>"##
);

pub(crate) fn file_kind(name: &str, is_video: bool) -> &'static str {
    if is_video {
        return "video";
    }
    let ext = std::path::Path::new(name)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    match ext.to_ascii_lowercase().as_str() {
        "png" | "jpeg" | "jpg" | "gif" | "bmp" | "webp" | "svg" | "tiff" => "photo",
        "mp3" | "wav" | "flac" | "ogg" | "wma" | "aac" | "m4a" => "audio",
        "avi" | "mkv" | "mp4" | "mov" | "wmv" | "rmvb" | "webm" | "mpg" => "video",
        "zip" | "rar" | "7z" | "gz" | "tar" | "bz2" => "archive",
        "txt" | "doc" | "docx" | "log" | "rtf" | "md" | "csv" | "ini" => "text",
        _ => "unknown",
    }
}

pub fn file_icon_svg(name: &str, is_video: bool) -> &'static str {
    match file_kind(name, is_video) {
        "video" => VIDEO,
        "photo" => PHOTO,
        "audio" => AUDIO,
        "archive" => ARCHIVE,
        "text" => TEXT,
        _ => UNKNOWN,
    }
}

pub fn avatar_svg(contact: &str) -> String {
    // QQ adds a numeric account suffix to chat captions, but not to the toast.
    let name = contact.split(['(', '（']).next().unwrap_or_default().trim();
    let key = name
        .chars()
        .fold(0u32, |n, c| n.wrapping_mul(31).wrapping_add(c as u32));
    let (sky, coat, hair, style) = match key % 6 {
        0 => (
            "#95caff",
            "#345d94",
            "#242535",
            r##"<path d="M11 28Q6 8 31 5Q55 5 53 29L41 16L38 24L26 19Z"/>"##,
        ),
        1 => (
            "#ffe495",
            "#bb4035",
            "#642c16",
            r##"<path d="M10 31Q7 6 34 7Q57 6 53 32L44 19L31 25L22 20Z"/><path fill="#cb4031" d="M9 19Q16 -2 42 6Q52 9 52 19L59 24Z"/>"##,
        ),
        2 => (
            "#ecb9d5",
            "#973661",
            "#4a2f39",
            r##"<circle cx="12" cy="14" r="9"/><circle cx="51" cy="14" r="9"/><path d="M11 31Q6 6 32 5Q53 5 53 33L39 19L17 27Z"/>"##,
        ),
        3 => (
            "#89dacc",
            "#187461",
            "#243037",
            r##"<path d="M11 28L6 12L18 14L24 2L31 8L47 2L54 25L38 18Z"/><g fill="none" stroke="#333" stroke-width="2"><circle cx="23" cy="31" r="7"/><circle cx="41" cy="31" r="7"/><path d="M30 31H34"/></g>"##,
        ),
        4 => (
            "#aba9ef",
            "#524785",
            "#352331",
            r##"<path d="M10 53Q0 5 31 5Q61 3 54 53L47 39L45 20L33 23L33 17L16 26L16 44Z"/><circle cx="47" cy="17" r="5" fill="#ff969b"/>"##,
        ),
        _ => (
            "#ffc399",
            "#2a425a",
            "#65402c",
            r##"<path d="M11 33Q4 5 32 4Q59 4 53 31L43 20L35 23L31 17L16 23Z"/><path fill="#3387bb" d="M9 22Q9 1 33 2Q55 3 54 19Z"/><path stroke="#fff" stroke-width="3" d="M12 16L53 13"/>"##,
        ),
    };
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="{sky}"/><path fill="white" opacity=".43" d="M0 47L64 12V64H0Z"/>
      <path fill="{coat}" d="M4 64Q9 45 32 45Q56 45 60 64Z"/><path fill="white" d="M20 47L32 58L44 47Z"/>
      <ellipse cx="32" cy="30" rx="21" ry="20" fill="#ffe0b4" stroke="#b57958"/>
      <path d="M23 29V32M41 29V32" stroke="#35252c" stroke-width="4" stroke-linecap="round"/>
      <path fill="none" stroke="#af493e" stroke-width="2" d="M27 39Q32 44 37 39"/><path stroke="#f3a487" stroke-width="3" d="M16 36H22M42 36H48"/><g fill="{hair}">{style}</g></svg>"##
    )
}

pub fn desktop_icon_svg(label: &str) -> &'static str {
    let lower = label.to_ascii_lowercase();
    if label.contains("电脑") || lower.contains("computer") {
        SVG_ICON_MY_COMPUTER
    } else if label.contains("回收") || lower.contains("recycle") {
        SVG_ICON_RECYCLE_BIN
    } else if lower.contains("internet") || lower.contains("ie") || label.contains("浏览") {
        SVG_ICON_IE
    } else if lower.contains("qq") {
        SVG_ICON_QQ_SHORTCUT
    } else if label.contains("影音") || lower.contains("media") || lower.contains("player") {
        SVG_ICON_MEDIA_PLAYER
    } else if lower.contains("word") || (label.contains("文档") && lower.contains("microsoft")) {
        SVG_ICON_WORD
    } else {
        SVG_ICON_FOLDER
    }
}

/// Generates a crisp vector audio waveform SVG with highlighted anomaly regions & measurement bracket.
pub fn build_waveform_svg(markers: &[WaveformMarker], has_span: bool, dark_mode: bool) -> String {
    let bars = 72usize;
    let w = 640.0f32;
    let h = 112.0f32;
    let mid_y = 48.0f32;
    let mut svg = String::with_capacity(4096);
    svg.push_str(&format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}">"##,
        w as u32, h as u32
    ));

    // Subtle center baseline
    let axis_col = if dark_mode { "#2E3340" } else { "#DDD8CE" };
    svg.push_str(&format!(
        r##"<line x1="12" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="{}" stroke-width="1.2"/>"##,
        mid_y,
        w - 12.0,
        mid_y,
        axis_col
    ));

    let mut hash: u64 = 0x5A17_9C23_4411_8821;
    for i in 0..bars {
        let frac = (i as f32 + 0.5) / bars as f32;
        hash ^= hash << 13;
        hash ^= hash >> 7;
        hash ^= hash << 17;
        let rnd = ((hash & 0xFFFF) as f32) / 65535.0;

        let mut in_marker = false;
        let mut amp = 5.0 + rnd * 10.0;
        for m in markers {
            let half = (m.span * 0.5).max(0.04);
            let dist = (frac - m.at).abs();
            if dist <= half {
                in_marker = true;
                let bell = ((1.0 - dist / half) * std::f32::consts::FRAC_PI_2).sin();
                amp = amp.max(13.0 + bell * (23.0 + rnd * 14.0));
            }
        }
        let x = 14.0 + frac * (w - 28.0);
        let fill = if in_marker {
            if dark_mode {
                "#F56556"
            } else {
                "#C94B38"
            }
        } else if dark_mode {
            "#5C6475"
        } else {
            "#9A968E"
        };
        let bar_h = (amp * 2.0).clamp(6.0, 74.0);
        let y = mid_y - bar_h * 0.5;
        svg.push_str(&format!(
            r##"<rect x="{:.1}" y="{:.1}" width="4.4" height="{:.1}" rx="2" fill="{}"/>"##,
            x, y, bar_h, fill
        ));
    }

    if has_span && markers.len() >= 2 {
        let x0 = 14.0 + markers[0].at.clamp(0.05, 0.95) * (w - 28.0);
        let x1 = 14.0 + markers[1].at.clamp(0.05, 0.95) * (w - 28.0);
        let y = 97.0;
        let br_col = if dark_mode { "#8C96AA" } else { "#8C867B" };
        svg.push_str(&format!(
            r##"<path d="M{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1} L{:.1},{:.1}" fill="none" stroke="{}" stroke-width="2"/>"##,
            x0,
            y - 8.0,
            x0,
            y,
            x1,
            y,
            x1,
            y - 8.0,
            br_col
        ));
    }

    svg.push_str("</svg>");
    svg
}

/// Built-in V2.5 extended icon catalog (18+ new icons for macOS Aqua, XP, and AI apps).
pub const SVG_ICON_FINDER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><linearGradient id="fnL" x2="0" y2="1"><stop stop-color="#76C4FF"/><stop offset="1" stop-color="#227CE8"/></linearGradient>
  <linearGradient id="fnR" x2="0" y2="1"><stop stop-color="#FFFFFF"/><stop offset="1" stop-color="#D4E2F2"/></linearGradient></defs>
  <rect x="6" y="6" width="52" height="52" rx="12" fill="url(#fnR)" stroke="#4C6D96" stroke-width="2"/>
  <path d="M18,6 H34 C29,22 29,34 33,38 H26 C26,48 29,54 34,58 H18 A12,12 0 0 1 6,46 V18 A12,12 0 0 1 18,6 Z" fill="url(#fnL)"/>
  <line x1="22" y1="20" x2="22" y2="28" stroke="#182C4C" stroke-width="3" stroke-linecap="round"/>
  <line x1="42" y1="20" x2="42" y2="28" stroke="#182C4C" stroke-width="3" stroke-linecap="round"/>
  <path d="M19,40 Q32,50 45,40" fill="none" stroke="#182C4C" stroke-width="3" stroke-linecap="round"/>
</svg>"##;

pub const SVG_ICON_SAFARI: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><radialGradient id="sfBg" cx="35%" cy="30%" r="70%"><stop stop-color="#84D8FF"/><stop offset="0.55" stop-color="#2688F0"/><stop offset="1" stop-color="#0E4AA6"/></radialGradient></defs>
  <circle cx="32" cy="32" r="27" fill="url(#sfBg)" stroke="#DCE6F4" stroke-width="3"/>
  <polygon points="32,32 46,18 37,37" fill="#EA4335"/>
  <polygon points="32,32 18,46 27,27" fill="#FFFFFF"/>
  <circle cx="32" cy="32" r="2.6" fill="#DCE2EC"/>
</svg>"##;

pub const SVG_ICON_MAIL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><linearGradient id="mlBg" x2="0" y2="1"><stop stop-color="#64B8FF"/><stop offset="1" stop-color="#1D70DC"/></linearGradient></defs>
  <rect x="6" y="10" width="52" height="44" rx="10" fill="url(#mlBg)" stroke="#164E9C" stroke-width="1.8"/>
  <rect x="12" y="18" width="40" height="28" rx="3" fill="#FFFFFF"/>
  <path d="M12,20 L32,35 L52,20" fill="none" stroke="#88A4C8" stroke-width="2.2" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_ICON_NOTES: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="10" y="6" width="44" height="52" rx="6" fill="#FFF7B8" stroke="#B89A3A" stroke-width="1.8"/>
  <rect x="10" y="6" width="44" height="12" rx="5" fill="#9E6A2C"/>
  <line x1="16" y1="27" x2="48" y2="27" stroke="#DFC872" stroke-width="1.5"/>
  <line x1="16" y1="36" x2="48" y2="36" stroke="#DFC872" stroke-width="1.5"/>
  <line x1="16" y1="45" x2="42" y2="45" stroke="#DFC872" stroke-width="1.5"/>
</svg>"##;

pub const SVG_ICON_MUSIC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><linearGradient id="msBg" x2="0" y2="1"><stop stop-color="#62B6FF"/><stop offset="1" stop-color="#6E52F0"/></linearGradient></defs>
  <circle cx="32" cy="32" r="27" fill="url(#msBg)" stroke="#D8E8FF" stroke-width="2.5"/>
  <path d="M26,43 V21 L44,17 V39" fill="none" stroke="#FFFFFF" stroke-width="3.4" stroke-linecap="round" stroke-linejoin="round"/>
  <circle cx="22" cy="43" r="5" fill="#FFFFFF"/><circle cx="40" cy="39" r="5" fill="#FFFFFF"/>
</svg>"##;

pub const SVG_ICON_WECHAT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#07C160"/>
  <ellipse cx="26" cy="27" rx="14" ry="11" fill="#FFFFFF"/>
  <ellipse cx="40" cy="37" rx="12" ry="9.5" fill="#E6FCEB" stroke="#07C160" stroke-width="1.6"/>
  <circle cx="21" cy="25" r="2" fill="#07C160"/><circle cx="30" cy="25" r="2" fill="#07C160"/>
  <circle cx="36" cy="36" r="1.8" fill="#07C160"/><circle cx="44" cy="36" r="1.8" fill="#07C160"/>
</svg>"##;

pub const SVG_ICON_IMESSAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><linearGradient id="imBg" x2="0" y2="1"><stop stop-color="#6CE87A"/><stop offset="1" stop-color="#22B836"/></linearGradient></defs>
  <rect x="6" y="6" width="52" height="52" rx="13" fill="url(#imBg)"/>
  <path d="M32,16 C20,16 12,23 12,32 C12,37 15,41 19,44 L16,51 L25,47 C27,48 30,48 32,48 C44,48 52,41 52,32 C52,23 44,16 32,16 Z" fill="#FFFFFF"/>
</svg>"##;

pub const SVG_ICON_VSCODE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#1B2838"/>
  <path d="M46,14 L22,38 L14,32 L46,14 Z" fill="#29A4F4"/>
  <path d="M46,50 L22,26 L14,32 L46,50 Z" fill="#1E82D6"/>
  <rect x="42" y="14" width="7" height="36" rx="2" fill="#46BEFF"/>
</svg>"##;

pub const SVG_ICON_CALCULATOR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="12" y="6" width="40" height="52" rx="7" fill="#32363E" stroke="#626874" stroke-width="1.8"/>
  <rect x="17" y="11" width="30" height="12" rx="2" fill="#B8D8BA"/>
  <g fill="#6E7480"><rect x="17" y="28" width="8" height="7" rx="2"/><rect x="28" y="28" width="8" height="7" rx="2"/><rect x="17" y="38" width="8" height="7" rx="2"/><rect x="28" y="38" width="8" height="7" rx="2"/><rect x="17" y="48" width="19" height="6" rx="2"/></g>
  <g fill="#F09436"><rect x="39" y="28" width="8" height="7" rx="2"/><rect x="39" y="38" width="8" height="16" rx="2"/></g>
</svg>"##;

pub const SVG_ICON_CALENDAR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="8" y="8" width="48" height="48" rx="9" fill="#FFFFFF" stroke="#C8CCD4" stroke-width="1.8"/>
  <path d="M8,17 A9,9 0 0 1 17,8 H47 A9,9 0 0 1 56,17 V22 H8 Z" fill="#E0463C"/>
  <text x="32" y="47" font-size="23" font-family="sans-serif" font-weight="bold" text-anchor="middle" fill="#22252C">08</text>
</svg>"##;

pub const SVG_ICON_PDF: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <path d="M14,6 H40 L52,18 V56 H14 Z" fill="#FFFFFF" stroke="#B84238" stroke-width="2"/>
  <rect x="10" y="32" width="44" height="18" rx="3" fill="#D93B30"/>
  <text x="32" y="45" font-size="13" font-family="sans-serif" font-weight="bold" text-anchor="middle" fill="#FFFFFF">PDF</text>
</svg>"##;

pub const SVG_ICON_EXCEL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="8" y="8" width="48" height="48" rx="9" fill="#1D7044"/>
  <text x="32" y="41" font-size="26" font-family="sans-serif" font-weight="bold" text-anchor="middle" fill="#FFFFFF">X</text>
</svg>"##;

pub const SVG_ICON_PPT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="8" y="8" width="48" height="48" rx="9" fill="#D24726"/>
  <text x="32" y="41" font-size="26" font-family="sans-serif" font-weight="bold" text-anchor="middle" fill="#FFFFFF">P</text>
</svg>"##;

pub const SVG_ICON_PHOTOS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="7" y="10" width="50" height="44" rx="7" fill="#FFFFFF" stroke="#9EA8B8" stroke-width="2"/>
  <rect x="12" y="15" width="40" height="30" rx="2" fill="#6EC2FF"/>
  <circle cx="22" cy="24" r="4.5" fill="#FFE678"/>
  <polygon points="12,45 27,28 38,40 44,33 52,45" fill="#3E9E52"/>
</svg>"##;

pub const SVG_ICON_VOICE_MEMO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#1C1E24"/>
  <g stroke="#F04A42" stroke-width="3" stroke-linecap="round">
    <line x1="16" y1="28" x2="16" y2="36"/><line x1="24" y1="20" x2="24" y2="44"/>
    <line x1="32" y1="14" x2="32" y2="50"/><line x1="40" y1="22" x2="40" y2="42"/>
    <line x1="48" y1="27" x2="48" y2="37"/>
  </g>
</svg>"##;

pub const SVG_ICON_SETTINGS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#AEB4BE"/>
  <circle cx="32" cy="32" r="14" fill="none" stroke="#424852" stroke-width="6" stroke-dasharray="6 4"/>
  <circle cx="32" cy="32" r="6" fill="#ECEEF2" stroke="#424852" stroke-width="2"/>
</svg>"##;

pub const SVG_ICON_TRASH_FULL: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <polygon points="14,16 50,16 45,56 19,56" fill="#DCE4EE" stroke="#6E7C90" stroke-width="2"/>
  <ellipse cx="32" cy="16" rx="18" ry="5" fill="#F2F6FA" stroke="#6E7C90" stroke-width="1.8"/>
  <path d="M20,24 L22,50 M28,24 L29,51 M36,24 L35,51 M44,24 L42,50" stroke="#8E9CB0" stroke-width="1.6"/>
</svg>"##;

pub const SVG_ICON_CLOUD_DRIVE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="12" fill="#EAF3FF"/>
  <path d="M18,42 H46 A9,9 0 0 0 45,24 A13,13 0 0 0 21,22 A10,10 0 0 0 18,42 Z" fill="#3B8BF5"/>
</svg>"##;

pub const SVG_ICON_MAC_HD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs><linearGradient id="hdTop" x2="0" y2="1"><stop stop-color="#F2F4F8"/><stop offset="1" stop-color="#B8C0CC"/></linearGradient></defs>
  <polygon points="16,14 48,14 55,44 9,44" fill="url(#hdTop)" stroke="#687280" stroke-width="1.6"/>
  <rect x="9" y="44" width="46" height="10" rx="2" fill="#8C96A4" stroke="#545E6C" stroke-width="1.6"/>
  <circle cx="48" cy="49" r="2.2" fill="#52E068"/>
</svg>"##;

pub const SVG_ICON_CLAUDE_APP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="13" fill="#D97757"/>
  <g stroke="#FAF9F5" stroke-width="3.4" stroke-linecap="round">
    <line x1="32" y1="15" x2="32" y2="49"/><line x1="15" y1="32" x2="49" y2="32"/>
    <line x1="20" y1="20" x2="44" y2="44"/><line x1="44" y1="20" x2="20" y2="44"/>
  </g>
</svg>"##;

pub const SVG_ICON_CHATGPT_APP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="13" fill="#10A37F"/>
  <g fill="none" stroke="#FFFFFF" stroke-width="3.4" stroke-linecap="round">
    <circle cx="32" cy="23" r="8"/><circle cx="40" cy="28" r="8"/><circle cx="40" cy="37" r="8"/>
    <circle cx="32" cy="41" r="8"/><circle cx="24" cy="37" r="8"/><circle cx="24" cy="28" r="8"/>
  </g>
</svg>"##;

pub const SVG_ICON_GEMINI_APP: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <rect x="6" y="6" width="52" height="52" rx="13" fill="#1A1D26"/>
  <defs><linearGradient id="ga" x1="0" y1="0" x2="1" y2="1"><stop offset="0%" stop-color="#4285F4"/><stop offset="55%" stop-color="#9B72CB"/><stop offset="100%" stop-color="#D96570"/></linearGradient></defs>
  <path d="M32,12 C34,24 40,30 52,32 C40,34 34,40 32,52 C30,40 24,34 12,32 C24,30 30,24 32,12 Z" fill="url(#ga)"/>
</svg>"##;

/// Resolves any built-in icon short logical ID or Chinese label to its vector SVG markup.
pub fn resolve_icon_svg_or_path(key: &str) -> &'static str {
    let norm = key.trim().replace('-', "_").to_ascii_lowercase();
    match norm.as_str() {
        "finder" => SVG_ICON_FINDER,
        "safari" => SVG_ICON_SAFARI,
        "mail" | "email" | "outlook" => SVG_ICON_MAIL,
        "notes" | "notepad" | "memo" => SVG_ICON_NOTES,
        "music_player" | "music" | "itunes" => SVG_ICON_MUSIC,
        "wechat" | "weixin" => SVG_ICON_WECHAT,
        "imessage" | "messages" | "chat_app" => SVG_ICON_IMESSAGE,
        "vscode" | "code" => SVG_ICON_VSCODE,
        "calculator" | "calc" => SVG_ICON_CALCULATOR,
        "calendar" => SVG_ICON_CALENDAR,
        "pdf" => SVG_ICON_PDF,
        "excel" | "xls" | "xlsx" => SVG_ICON_EXCEL,
        "ppt" | "pptx" => SVG_ICON_PPT,
        "photos" | "preview" | "viewer" | "photo" => SVG_ICON_PHOTOS,
        "voice_memo" | "audio" => SVG_ICON_VOICE_MEMO,
        "settings" | "prefs" => SVG_ICON_SETTINGS,
        "trash_full" | "trash" | "bin" => SVG_ICON_TRASH_FULL,
        "cloud_drive" | "cloud" => SVG_ICON_CLOUD_DRIVE,
        "mac_hd" | "machd" | "macintosh hd" => SVG_ICON_MAC_HD,
        "claude" => SVG_ICON_CLAUDE_APP,
        "chatgpt" | "chat_gpt" | "gpt" => SVG_ICON_CHATGPT_APP,
        "gemini" | "ai" => SVG_ICON_GEMINI_APP,
        "terminal" | "cmd" => SVG_ICON_TERMINAL,
        "qq" => SVG_ICON_QQ_SHORTCUT,
        "ie" | "browser" => SVG_ICON_IE,
        "player" => SVG_ICON_MEDIA_PLAYER,
        "word" => SVG_ICON_WORD,
        "computer" => SVG_ICON_MY_COMPUTER,
        "folder" | "documents" => SVG_ICON_FOLDER,
        _ => desktop_icon_svg(key),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    #[test]
    fn extension_glyphs_and_video_override() {
        let names = ["a.JPG", "b.Wav", "v.avi", "z.zip", "n.TXT", "x.unknown"];
        let kinds: HashSet<_> = names.map(|n| file_icon_svg(n, false)).into_iter().collect();
        assert_eq!(kinds.len(), 6);
        assert_eq!(file_icon_svg("capture.raw", true), VIDEO);
        assert_eq!(file_icon_svg("notes", false), UNKNOWN);
    }
    #[test]
    fn qq_contact_identity_is_independent_of_number_suffix() {
        assert_eq!(avatar_svg("许平"), avatar_svg("许平(41526087)"));
        assert_eq!(avatar_svg("许平"), avatar_svg(" 许平 （41526087）"));
        let faces: HashSet<_> = (0..10).map(|n| avatar_svg(&format!("friend{n}"))).collect();
        assert_eq!(faces.len(), 6);
    }
}
