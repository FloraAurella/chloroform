use crate::schema::WaveformMarker;

/// Fallback lightweight SVG XP wallpaper (used only if procedural raster cache fails).
pub const SVG_XP_BLISS_WALLPAPER: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 1080">
  <defs>
    <linearGradient id="sky" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#1E62C6"/>
      <stop offset="50%" stop-color="#4B92E8"/>
      <stop offset="100%" stop-color="#B9D9FA"/>
    </linearGradient>
    <linearGradient id="hillFront" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#80C42E"/>
      <stop offset="50%" stop-color="#559B1F"/>
      <stop offset="100%" stop-color="#285F10"/>
    </linearGradient>
  </defs>
  <rect width="1920" height="1080" fill="url(#sky)"/>
  <path d="M0,645 Q520,565 1120,730 T1920,740 L1920,1080 L0,1080 Z" fill="url(#hillFront)"/>
</svg>"##;

// ============================================================================
// 1. GEMINI AGENT 2026 VISUAL ASSET SUITE (Screenshots 1 & 2)
// ============================================================================

/// Iconic 4-point concave radiant four-color Gemini Star (floating top-center of Agent chat).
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

/// Subtle midnight-sapphire ambient radial glow behind Gemini welcome screen (Screenshot 1).
pub const SVG_GEMINI_WELCOME_GLOW: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 600">
  <defs>
    <radialGradient id="wg" cx="50%" cy="54%" r="48%">
      <stop offset="0%" stop-color="#2D52C4" stop-opacity="0.72"/>
      <stop offset="38%" stop-color="#1E3686" stop-opacity="0.46"/>
      <stop offset="72%" stop-color="#141F4A" stop-opacity="0.18"/>
      <stop offset="100%" stop-color="#121214" stop-opacity="0"/>
    </radialGradient>
  </defs>
  <rect width="600" height="600" fill="url(#wg)"/>
</svg>"##;

/// Top dark fade gradient scrim under the floating Gemini star (Screenshot 2).
pub const SVG_GEMINI_TOP_SCRIM: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 120" preserveAspectRatio="none">
  <defs>
    <linearGradient id="ts" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#121214" stop-opacity="0.98"/>
      <stop offset="45%" stop-color="#121214" stop-opacity="0.82"/>
      <stop offset="100%" stop-color="#121214" stop-opacity="0"/>
    </linearGradient>
  </defs>
  <rect width="400" height="120" fill="url(#ts)"/>
</svg>"##;

pub const SVG_GEMINI_SIDEBAR_TOGGLE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="4" y="5" width="20" height="18" rx="3.5" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
  <line x1="10.5" y1="5.5" x2="10.5" y2="22.5" stroke="#9A9EA8" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_NEW_CHAT: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <path d="M18.5,5.5 L22.5,9.5 L11.5,20.5 L6.5,21.5 L7.5,16.5 Z" fill="none" stroke="#A6AAB4" stroke-width="1.8" stroke-linejoin="round"/>
  <line x1="15.8" y1="8.2" x2="19.8" y2="12.2" stroke="#A6AAB4" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_LIBRARY: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="5" y="5" width="7.5" height="7.5" rx="2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
  <rect x="15.5" y="5" width="7.5" height="7.5" rx="2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
  <rect x="5" y="15.5" width="7.5" height="7.5" rx="2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
  <rect x="15.5" y="15.5" width="7.5" height="7.5" rx="2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_SCHEDULE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="14" cy="14" r="9.2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
  <path d="M14,8.8 L14,14.2 L18,16.4" fill="none" stroke="#9A9EA8" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_GEMINI_CUSTOMIZE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <polygon points="14,4.2 22.5,9.1 22.5,18.9 14,23.8 5.5,18.9 5.5,9.1" fill="none" stroke="#9A9EA8" stroke-width="1.8" stroke-linejoin="round"/>
  <circle cx="14" cy="14" r="3.2" fill="none" stroke="#9A9EA8" stroke-width="1.8"/>
</svg>"##;

pub const SVG_GEMINI_GEAR: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="14" cy="14" r="4.2" fill="none" stroke="#8C909A" stroke-width="1.8"/>
  <circle cx="14" cy="14" r="8.6" fill="none" stroke="#8C909A" stroke-width="2" stroke-dasharray="3.2 3.5"/>
</svg>"##;

pub const SVG_GEMINI_MIC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="10.2" y="4.5" width="7.6" height="12" rx="3.8" fill="none" stroke="#B6BAC4" stroke-width="1.9"/>
  <path d="M7.2,13.5 C7.2,17.4 10.2,20.2 14,20.2 C17.8,20.2 20.8,17.4 20.8,13.5" fill="none" stroke="#B6BAC4" stroke-width="1.9" stroke-linecap="round"/>
  <line x1="14" y1="20.2" x2="14" y2="23.8" stroke="#B6BAC4" stroke-width="1.9" stroke-linecap="round"/>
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
  <polygon points="4,11 9,11 15,6 15,22 9,17 4,17" fill="#DCE9F8" stroke="#2D4A70" stroke-width="1.3" stroke-linejoin="round"/>
  <path d="M18.5,10.5 Q21.5,14 18.5,17.5" fill="none" stroke="#FFFFFF" stroke-width="1.8" stroke-linecap="round"/>
  <path d="M21.2,7.8 Q25.8,14 21.2,20.2" fill="none" stroke="#CFE5FF" stroke-width="1.6" stroke-linecap="round"/>
</svg>"##;

pub const SVG_TRAY_NET: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="3" y="4" width="12" height="10" rx="1.5" fill="#3288E8" stroke="#E4F0FF" stroke-width="1.3"/>
  <rect x="6" y="14" width="6" height="2" fill="#DCEAFF"/>
  <rect x="13" y="12" width="12" height="10" rx="1.5" fill="#46B8FF" stroke="#FFFFFF" stroke-width="1.3"/>
  <rect x="16" y="22" width="6" height="2" fill="#DCEAFF"/>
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
</svg>"##;

// ============================================================================
// 3. QQ 2008 & IE6 TOOLBAR SKEUOMORPHIC SVG ICONS (ZERO MISSING EMOJIS!)
// ============================================================================

pub const SVG_QQ_SMS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="3" y="6" width="22" height="16" rx="2.5" fill="#FFE68A" stroke="#B27B16" stroke-width="1.5"/>
  <polyline points="4,7 14,15 24,7" fill="none" stroke="#B27B16" stroke-width="1.6"/>
</svg>"##;

pub const SVG_QQ_VIDEO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="3" y="7" width="16" height="14" rx="2.5" fill="#4BA2F2" stroke="#1E5CA8" stroke-width="1.5"/>
  <polygon points="19,11 25,8 25,20 19,17" fill="#3284D8" stroke="#1E5CA8" stroke-width="1.4" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_QQ_VOICE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="10" y="4" width="8" height="12" rx="4" fill="#62B854" stroke="#286E22" stroke-width="1.5"/>
  <path d="M7,13 C7,17 10,20 14,20 C18,20 21,17 21,13 M14,20 L14,24 M10,24 L18,24" fill="none" stroke="#286E22" stroke-width="1.8" stroke-linecap="round"/>
</svg>"##;

pub const SVG_QQ_SENDFILE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <path d="M3,8 L11,8 L13,11 L24,11 L24,22 L3,22 Z" fill="#FFD966" stroke="#A67414" stroke-width="1.4"/>
  <path d="M14,18 L14,10 M10.5,13 L14,9.5 L17.5,13" fill="none" stroke="#1D6AD6" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_QQ_INVITE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="11" cy="10" r="4" fill="#5CA8F2" stroke="#22589C" stroke-width="1.4"/>
  <path d="M4,22 C5,17 8,15 11,15 C14,15 17,17 18,22 Z" fill="#5CA8F2" stroke="#22589C" stroke-width="1.4"/>
  <path d="M21,11 L21,19 M17,15 L25,15" stroke="#2DA448" stroke-width="2.4" stroke-linecap="round"/>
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
</svg>"##;

pub const SVG_QQ_SCISSORS: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="8.5" cy="19.5" r="3.4" fill="none" stroke="#2C62A8" stroke-width="1.8"/>
  <circle cx="19.5" cy="19.5" r="3.4" fill="none" stroke="#2C62A8" stroke-width="1.8"/>
  <line x1="10.5" y1="16.8" x2="20" y2="5.5" stroke="#4C5868" stroke-width="2" stroke-linecap="round"/>
  <line x1="17.5" y1="16.8" x2="8" y2="5.5" stroke="#4C5868" stroke-width="2" stroke-linecap="round"/>
</svg>"##;

pub const SVG_QQ_IMAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="3" y="5" width="22" height="18" rx="2" fill="#EBF5FF" stroke="#4A7CB4" stroke-width="1.5"/>
  <circle cx="9.5" cy="10.5" r="2.2" fill="#FFB830"/>
  <polygon points="4.5,21.5 11,13.5 16,18 19.5,14.5 23.5,21.5" fill="#52A84A"/>
</svg>"##;

pub const SVG_QQ_NUDGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <rect x="8" y="6" width="12" height="16" rx="2" fill="#6BB6FF" stroke="#225A9E" stroke-width="1.5"/>
  <path d="M4,10 L4,18 M24,10 L24,18" stroke="#D96B27" stroke-width="2" stroke-linecap="round"/>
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
</svg>"##;

pub const SVG_IE_FORWARD: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <circle cx="14" cy="14" r="11.5" fill="#C4D4C4" stroke="#8A9C8A" stroke-width="1.4"/>
  <path d="M9.5,14 L18.5,14 M14.5,9.5 L19,14 L14.5,18.5" fill="none" stroke="#F4F8F4" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/>
</svg>"##;

pub const SVG_IE_REFRESH: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <path d="M21,11 A8,8 0 1,0 21.5,16.5" fill="none" stroke="#2D9642" stroke-width="2.4" stroke-linecap="round"/>
  <polygon points="22,6 23,13 16,12" fill="#2D9642"/>
</svg>"##;

pub const SVG_IE_HOME: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 28 28">
  <polygon points="14,5 24,13 21,13 21,23 7,23 7,13 4,13" fill="#E8D8A8" stroke="#5A6E8C" stroke-width="1.5" stroke-linejoin="round"/>
  <polygon points="14,5 24,13 4,13" fill="#3B7CD4" stroke="#1E4C94" stroke-width="1.3"/>
  <rect x="12" y="16" width="4" height="7" fill="#9E6A38"/>
</svg>"##;

pub const SVG_CHECK_GREEN: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">
  <circle cx="16" cy="16" r="12.5" fill="#2CA85A"/>
  <path d="M10,16.5 L14.2,20.8 L22.2,11.6" fill="none" stroke="#FFFFFF" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/>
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

pub const SVG_FILE_DOC: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 48">
  <defs>
    <linearGradient id="fd" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#FFFFFF"/>
      <stop offset="100%" stop-color="#DCE8F8"/>
    </linearGradient>
  </defs>
  <path d="M4,4 L26,4 L36,14 L36,44 L4,44 Z" fill="url(#fd)" stroke="#5C7FA8" stroke-width="2"/>
  <path d="M26,4 L26,14 L36,14 Z" fill="#BDD2EC" stroke="#5C7FA8" stroke-width="1.6"/>
  <rect x="9" y="20" width="22" height="15" rx="2" fill="#4A8FE2"/>
  <polygon points="10,34 18,25 24,30.5 28,27 31,34" fill="#DDF0FF"/>
  <circle cx="14" cy="24" r="1.8" fill="#FFE680"/>
</svg>"##;

pub const SVG_AVATAR_RETRO: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">
  <defs>
    <linearGradient id="avBg" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#DCEBFF"/>
      <stop offset="100%" stop-color="#A8C8EC"/>
    </linearGradient>
  </defs>
  <rect width="64" height="64" rx="4" fill="url(#avBg)"/>
  <path d="M10,64 C13,46 21,41 32,41 C43,41 51,46 54,64 Z" fill="#2F5FA2"/>
  <path d="M25,41 L32,50 L39,41 Z" fill="#FFFFFF" opacity="0.85"/>
  <circle cx="32" cy="26.5" r="13.5" fill="#F2C498"/>
  <path d="M18,24 C18,12 24,9 32,9 C40,9 46,13 46,24 C42,18.5 22,18.5 18,24 Z" fill="#26201D"/>
  <circle cx="27" cy="26.5" r="1.8" fill="#1E1E1E"/>
  <circle cx="37" cy="26.5" r="1.8" fill="#1E1E1E"/>
  <path d="M27,33.5 Q32,36 37,33.5" fill="none" stroke="#8C5332" stroke-width="1.9" stroke-linecap="round"/>
</svg>"##;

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
