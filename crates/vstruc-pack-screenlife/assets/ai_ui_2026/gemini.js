function gemSidebar(s) {
  const nav = [
    ['star', 'Agent', 'agent'],
    ['new', '发起新对话', 'welcome'],
    ['grid', '库', ''],
    ['clock', '已安排', ''],
    ['custom', '自定义', ''],
    ['more', '更多', '']
  ];
  const history = s.history ?? geminiHistory;
  const isRunning = s.view === 'chat' && s.sub === 'thinking';
  const defaultSel = s.view === 'chat'
    ? (s.sub === 'audio' ? 1 : s.sub === 'deep' ? 3 : 0)
    : -1;
  const selected = s.view === 'welcome' || s.view === 'agent' ? -1 : (s.selected ?? defaultSel);

  return `<aside class="gm-side">
    <div class="gm-brand">Gemini ${gi('search', 18)}<button data-action="sidebar" aria-label="收起侧栏">${gi('panel', 18)}</button></div>
    <div class="gm-menu">
      ${nav.map(([icon, name, action]) => {
        const active = (action === 'agent' && s.view === 'agent') || (action === 'welcome' && s.view === 'welcome');
        return `<div class="${active ? 'active-nav' : ''}" ${action ? `data-action="${action}"` : ''}>${gi(icon, 17)}<span>${name}</span></div>`;
      }).join('')}
      <section>笔记本</section>
      <div>${gi('plus', 17)}<span>新建笔记本</span></div>
      <section>全部${gi('filter', 16)}</section>
    </div>
    <div class="gm-history">${history.map((name, i) => {
      const cur = i === selected;
      return `<div class="${cur ? 'current' : ''}" data-action="history" data-index="${i}"><span>${esc(name)}</span>${cur && isRunning ? '<i class="gm-side-spin" aria-hidden="true"></i>' : ''}</div>`;
    }).join('')}</div>
    <div class="gm-profile"><img alt="" src="avatar.png"><span>${esc(s.user)}<small>${esc(s.plan ?? 'Pro')}</small></span>${gi('settings', 19)}</div>
  </aside>`;
}

function gemEffortSuffix(effort) {
  if (effort === 'high') return '高';
  if (effort === 'medium') return '中';
  return ''; // Low effort hides thinking intensity completely
}

function gemModelButton(s, placement = 'top') {
  const baseName = String(s.model || '氖').trim();
  const suffix = gemEffortSuffix(s.effort);
  return `<span class="gm-model-wrap gm-model-${placement}">
    <button class="gm-model" data-action="toggle-model-menu" aria-expanded="${Boolean(s.menu)}">
      <b class="gm-model-name">${esc(baseName)}</b>${suffix ? `<span class="gm-effort">·${suffix}</span>` : ''}${gi('down', 15)}
    </button>
    ${s.menu ? gemModelPopover(s, placement) : ''}
  </span>`;
}

function gemModelPopover(s, placement) {
  const models = previewApps.gemini.models;
  const efforts = [
    ['low', '低', '快速'],
    ['medium', '中', '均衡'],
    ['high', '高', '深度']
  ];
  return `<div class="gm-model-menu gm-menu-${placement}" role="menu">
    <div class="gm-menu-label">选择模型</div>
    <div class="gm-menu-models">${models.map(m => `
      <button class="gm-menu-item ${s.model === m.id ? 'is-selected' : ''}" data-action="pick-model" data-model="${esc(m.id)}">
        <span><b>${esc(m.id)}</b><small>${esc(m.desc)}</small></span>
        ${s.model === m.id ? gi('checkCircle', 16) : ''}
      </button>`).join('')}
    </div>
    <div class="gm-menu-sep"></div>
    <div class="gm-menu-label">思考强度</div>
    <div class="gm-effort-seg">${efforts.map(([key, label, hint]) => `
      <button data-action="pick-effort" data-effort="${key}" aria-pressed="${s.effort === key}">
        <b>${label}</b><small>${hint}</small>
      </button>`).join('')}
    </div>
  </div>`;
}

function gemComposer(s, opts = {}) {
  const placeholder = opts.placeholder ?? '问问 Gemini';
  const hasDraft = Boolean(s.draft && s.draft.trim().length > 0);
  const streaming = Boolean(opts.streaming);
  const agent = Boolean(opts.agent);
  // Show model switcher inside composer on wide screens AND in Agent mode (since Agent header centers the 4-color star)
  const showInlineModel = !s.narrow || agent;

  let rightAction = '';
  if (streaming) {
    rightAction = `<button class="gm-stop-btn" data-action="answer-now" aria-label="停止生成">${gi('stop', 16)}</button>`;
  } else if (agent) {
    rightAction = `${gi('mic', 19)}<button class="gm-send-btn" aria-label="发送">${gi('sendUp', 18)}</button>`;
  } else {
    rightAction = `${gi('mic', 20)}<button class="gm-send-btn gm-draft-send" aria-label="发送">${gi('sendUp', 18)}</button>`;
  }

  return `<div class="gm-pill ${hasDraft ? 'has-draft' : ''} ${agent ? 'gm-pill-agent' : ''}">
    ${gi('plus', 21)}
    <textarea rows="1" data-draft aria-label="${esc(placeholder)}" placeholder="${esc(placeholder)}">${esc(s.draft)}</textarea>
    ${showInlineModel ? gemModelButton(s, 'bottom') : ''}
    ${rightAction}
  </div>`;
}

function gemHolidayBotSvg() {
  return `<svg viewBox="0 0 640 420" preserveAspectRatio="xMidYMid slice" role="img" aria-label="圣诞主题小机器人插画">
    <defs>
      <linearGradient id="gmCabinBg" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#19283B"/><stop offset="55%" stop-color="#283C52"/><stop offset="100%" stop-color="#20252C"/>
      </linearGradient>
      <radialGradient id="gmStarGlow" cx="50%" cy="62%" r="38%">
        <stop offset="0%" stop-color="#FFF7CE" stop-opacity="1"/>
        <stop offset="30%" stop-color="#FCD373" stop-opacity=".75"/>
        <stop offset="68%" stop-color="#F59E0B" stop-opacity=".24"/>
        <stop offset="100%" stop-color="#F59E0B" stop-opacity="0"/>
      </radialGradient>
      <linearGradient id="gmBotBody" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#F1F5F9"/><stop offset="100%" stop-color="#C8D2DE"/>
      </linearGradient>
      <linearGradient id="gmHatRed" x1="0" y1="0" x2="1" y2="1">
        <stop offset="0%" stop-color="#D9383A"/><stop offset="100%" stop-color="#8B1C1E"/>
      </linearGradient>
      <linearGradient id="gmWood" x1="0" y1="0" x2="0" y2="1">
        <stop offset="0%" stop-color="#5B3F2E"/><stop offset="100%" stop-color="#312017"/>
      </linearGradient>
    </defs>
    <rect width="640" height="420" fill="url(#gmCabinBg)"/>
    <rect x="0" y="0" width="96" height="420" fill="url(#gmWood)" opacity=".72"/>
    <rect x="544" y="0" width="96" height="420" fill="url(#gmWood)" opacity=".72"/>
    <rect x="0" y="346" width="640" height="74" fill="#3E2B20"/>
    <path d="M0 0h210c-22 36-52 62-104 72C62 80 28 70 0 88Z" fill="#1E3A2F"/>
    <path d="M640 0H430c22 36 56 64 108 74 44 8 74-2 102 18Z" fill="#1A352A"/>
    <path d="M40 52Q170 112 320 66T600 58" fill="none" stroke="#475569" stroke-width="2" opacity=".6"/>
    ${[[112,78],[162,90],[214,88],[266,78],[378,76],[432,86],[484,84],[532,74]].map(([x,y]) =>
      `<circle cx="${x}" cy="${y}" r="14" fill="#FDE68A" opacity=".2"/><circle cx="${x}" cy="${y}" r="4.2" fill="#FEF3C7"/>`
    ).join('')}
    ${[[130,150,2.5],[190,120,3],[480,145,2.5],[510,210,3.2],[152,238,2.2],[458,265,2.4],[228,178,2],[410,126,2.8]].map(([x,y,r]) =>
      `<circle cx="${x}" cy="${y}" r="${r}" fill="#E2E8F0" opacity=".45"/>`
    ).join('')}
    <rect x="498" y="138" width="38" height="52" rx="8" fill="#1F2937" stroke="#92400E" stroke-width="3"/>
    <ellipse cx="517" cy="164" rx="18" ry="22" fill="#FBBF24" opacity=".42"/>
    <ellipse cx="517" cy="164" rx="7" ry="11" fill="#FEF08A"/>
    <ellipse cx="320" cy="282" rx="190" ry="136" fill="url(#gmStarGlow)"/>
    <path d="M236 142C248 64 316 42 384 68c26 10 46 34 52 56-24-8-46 0-58 18Z" fill="url(#gmHatRed)"/>
    <circle cx="436" cy="126" r="19" fill="#F8FAFC"/>
    <rect x="224" y="134" width="192" height="32" rx="16" fill="#F8FAFC"/>
    <rect x="234" y="160" width="172" height="114" rx="38" fill="url(#gmBotBody)" stroke="#94A3B8" stroke-width="2"/>
    <rect x="252" y="178" width="136" height="76" rx="26" fill="#111827"/>
    <circle cx="292" cy="214" r="14" fill="#38BDF8"/>
    <circle cx="288" cy="209" r="4.5" fill="#E0F2FE"/>
    <circle cx="348" cy="214" r="14" fill="#38BDF8"/>
    <circle cx="344" cy="209" r="4.5" fill="#E0F2FE"/>
    <path d="M308 234q12 10 24 0" fill="none" stroke="#7DD3FC" stroke-width="3.5" stroke-linecap="round"/>
    <rect x="256" y="276" width="128" height="84" rx="34" fill="url(#gmBotBody)" stroke="#94A3B8" stroke-width="2"/>
    <path d="M256 296c-34 8-36 44-2 52l30 4" fill="none" stroke="#CBD5E1" stroke-width="22" stroke-linecap="round"/>
    <path d="M384 296c34 8 36 44 2 52l-30 4" fill="none" stroke="#CBD5E1" stroke-width="22" stroke-linecap="round"/>
    <path d="M320 274l13 26 29 4-21 20 5 29-26-14-26 14 5-29-21-20 29-4Z" fill="#FEF08A" stroke="#F59E0B" stroke-width="2.5" stroke-linejoin="round"/>
    <circle cx="320" cy="316" r="16" fill="#FFFFFF" opacity=".68"/>
  </svg>`;
}

function gemParticleLoader(t = 0, size = 20) {
  // Deterministic 2.4s continuous morph matching real Gemini 2026 recordings:
  // Pose A (4-dot diamond sparkle) <-> Pose B (horizontal ripple wave) <-> Pose C (tight orbiting cluster)
  const cycle = 2.4;
  const u = (((t % cycle) + cycle) % cycle) / cycle; // 0..1
  const smooth = x => x * x * (3 - 2 * x);
  const lerp = (a, b, k) => a + (b - a) * k;

  // Compute weights for Pose A (0.0..0.33), Pose B (0.33..0.67), Pose C (0.67..1.0)
  const spin = t * 1.55;
  const colors = ['#7BA8FF', '#A8C7FA', '#D3E3FD', '#6E9CFF'];
  const dots = [0, 1, 2, 3].map(i => {
    const aAngle = spin + i * (Math.PI / 2);
    const ax = 11 + Math.cos(aAngle) * 4.4;
    const ay = 11 + Math.sin(aAngle) * 4.4;
    const ar = 1.65 + 0.32 * Math.sin(t * 4.2 + i * 1.4);

    const bx = 4.2 + i * 4.55;
    const by = 11 + Math.sin(t * 5.8 - i * 0.95) * 2.1;
    const br = 1.45 + 0.52 * Math.max(0, Math.sin(t * 5.8 - i * 0.95));

    const cAngle = -spin * 1.35 + i * (Math.PI / 2) + 0.4;
    const cx = 11 + Math.cos(cAngle) * 2.35;
    const cy = 11 + Math.sin(cAngle) * 2.35;
    const cr = 1.8 + 0.35 * Math.cos(t * 3.8 + i);

    let x, y, r;
    if (u < 1 / 3) {
      const k = smooth(u * 3);
      x = lerp(ax, bx, k); y = lerp(ay, by, k); r = lerp(ar, br, k);
    } else if (u < 2 / 3) {
      const k = smooth((u - 1 / 3) * 3);
      x = lerp(bx, cx, k); y = lerp(by, cy, k); r = lerp(br, cr, k);
    } else {
      const k = smooth((u - 2 / 3) * 3);
      x = lerp(cx, ax, k); y = lerp(cy, ay, k); r = lerp(cr, ar, k);
    }
    const op = (0.72 + 0.28 * Math.sin(t * 4.6 + i * 1.55)).toFixed(2);
    return `<circle cx="${x.toFixed(2)}" cy="${y.toFixed(2)}" r="${r.toFixed(2)}" fill="${colors[i]}" opacity="${op}"/>`;
  }).join('');

  return `<svg class="gm-particle-loader" width="${size}" height="${size}" viewBox="0 0 22 22" aria-hidden="true">${dots}</svg>`;
}

function gemShimmerStyle(t = 0) {
  // Deterministic traveling silver-white highlight band (works even in .clean mode!)
  const pos = (220 - ((t * 95) % 240)).toFixed(1);
  return `background:linear-gradient(90deg,#7c818a 0%,#9aa0a6 32%,#f4f7fb 50%,#9aa0a6 68%,#7c818a 100%);background-size:220% 100%;background-position:${pos}% 0;-webkit-background-clip:text;background-clip:text;color:transparent`;
}

function gemStreamRich(text, limit) {
  // Soft-feathered Gemini token streaming: trailing 10 graphemes fade smoothly from 0.92 -> 0.10!
  const clean = String(text ?? '');
  const tokens = [];
  // Keep **bold** and `code` intact while slicing by grapheme count
  const segs = Array.from(new Intl.Segmenter('zh', { granularity: 'grapheme' }).segment(clean), s => s.segment);
  if (!Number.isFinite(limit) || limit >= segs.length) return rich(clean);
  const visibleCount = Math.max(0, Math.floor(limit));
  const tailLen = 10;
  const solidEnd = Math.max(0, visibleCount - tailLen);
  const solidRaw = segs.slice(0, solidEnd).join('');
  // Keep in-progress **bold** phrases bold during streaming (closing dangling **) so words never snap-reflow
  const starCount = (solidRaw.match(/\*\*/g) || []).length;
  const safeSolid = starCount % 2 === 1 ? `${solidRaw}**` : solidRaw;
  const tailChars = segs.slice(solidEnd, visibleCount).map((ch, idx, arr) => {
    if (ch === '\n') return '<br>';
    if (ch === '*') return '';
    const frac = (idx + 1) / Math.max(1, arr.length);
    const alpha = Math.max(0.08, 1.0 - frac * 0.88).toFixed(2);
    return `<span class="gm-tok" style="opacity:${alpha}">${esc(ch)}</span>`;
  }).join('');
  return rich(safeSolid) + tailChars;
}

function gemBlockWeight(b) {
  switch (b.type) {
    case 'heading':
    case 'p':
    case 'quote':
      return Math.max(6, Array.from(String(b.text || '')).length);
    case 'table':
      return Math.max(18, ((b.rows || []).length + 1) * 14);
    case 'ul':
    case 'ol':
      return (b.items || []).reduce((acc, it) => acc + Math.max(6, Array.from(String(it)).length), 0);
    case 'code':
      return Math.max(16, Math.round(Array.from(String(b.text || '')).length * 0.65) + (b.outputLines?.length ? 16 : 0));
    case 'image_result':
    case 'audio_player':
    case 'web_search':
    case 'file_chip':
    case 'alert_banner':
    case 'doc_card':
      return 22;
    case 'tool_steps':
    case 'thinking':
      return 0; // Completed thinking summary stays visible immediately when streaming begins
    default:
      return 12;
  }
}

function gemRenderStreamingBlocks(blocks, streamProgress, animT) {
  if (!Number.isFinite(streamProgress) || streamProgress >= 0.999) {
    return blocks.map(b => gemBlock(b, animT)).join('');
  }
  const totalWeight = blocks.reduce((acc, b) => acc + gemBlockWeight(b), 0);
  // Natural ease-out-in streaming curve
  const p = Math.max(0, Math.min(1, streamProgress));
  let budget = Math.max(2, Math.round(totalWeight * p));
  const out = [];
  for (const b of blocks) {
    const w = gemBlockWeight(b);
    if (w === 0) {
      out.push(gemBlock(b, animT));
      continue;
    }
    if (budget <= 0) break;
    if (budget >= w) {
      out.push(gemBlock(b, animT));
      budget -= w;
      continue;
    }
    // Partial block reveal!
    if (b.type === 'heading') {
      out.push(`<h3>${gemStreamRich(b.text, budget)}</h3>`);
    } else if (b.type === 'p' || !b.type) {
      out.push(`<p>${gemStreamRich(b.text, budget)}</p>`);
    } else if (b.type === 'ul' || b.type === 'ol') {
      let rem = budget;
      const lis = [];
      for (const item of (b.items || [])) {
        if (rem <= 0) break;
        const len = Array.from(String(item)).length;
        lis.push(`<li>${gemStreamRich(item, rem)}</li>`);
        rem -= len;
      }
      if (lis.length) out.push(`<${b.type}>${lis.join('')}</${b.type}>`);
    } else if (b.type === 'code') {
      const codeChars = Array.from(String(b.text || ''));
      const codeBudget = Math.floor(budget / 0.65);
      if (codeBudget < codeChars.length) {
        out.push(codeBlock(b.language, codeChars.slice(0, Math.max(4, codeBudget)).join(''), []));
      } else {
        out.push(codeBlock(b.language, b.text, b.outputLines));
      }
    } else {
      // Smooth card unveil (opacity + gentle blur-to-sharp + slight rise)
      const frac = Math.max(0.08, Math.min(1, budget / w));
      const blur = ((1 - frac) * 5.5).toFixed(1);
      const dy = ((1 - frac) * 10).toFixed(1);
      out.push(`<div class="gm-card-reveal" style="opacity:${frac.toFixed(2)};filter:blur(${blur}px);transform:translateY(${dy}px)">${gemBlock(b, animT)}</div>`);
    }
    budget = 0;
  }
  return out.join('');
}

function gemStepIcon(kind) {
  switch (kind) {
    case 'search': return gi('googleG', 16);
    case 'terminal': return gi('terminal', 15);
    case 'wrench': return gi('wrench', 15);
    case 'banana': return gi('banana', 16);
    case 'done': return gi('checkCircle', 15);
    default: return '';
  }
}

function gemBlock(b, animT = 0, animDur = 2.4) {
  const text = b.text ? rich(b.text) : '';
  switch (b.type) {
    case 'previous':
      return `<ul class="gm-prev"><li>${text}</li></ul>`;
    case 'heading':
      return `<h3>${text}</h3>`;
    case 'ol':
    case 'ul':
      return `<${b.type}>${b.items.map(item => `<li>${rich(item)}</li>`).join('')}</${b.type}>`;
    case 'suggestions':
      return `<h3 class="gm-next">${esc(b.title)}</h3><div class="gm-suggestions">${b.items.map(item => `<button data-action="draft">${esc(item)}${gi('arrow', 16)}</button>`).join('')}</div>`;
    case 'status':
      return `<div class="gm-status">${gemParticleLoader(animT, 20)}<span class="gm-shimmer-text" style="${gemShimmerStyle(animT)}">${esc(b.text)}</span></div>`;
    case 'tool_steps': {
      const items = b.items || [];
      if (b.running) {
        const t = Number.isFinite(animT) ? animT : 0;
        const dur = Math.max(0.8, Number(animDur || 2.4));
        // Beat 1 (0..0.42s): Authentic pure 4-dot particle loader alone (matches rec3 00:22-00:25 & rec2 02:48!)
        if (b.animated && t < 0.42) {
          return `<div class="gm-think-solo">${gemParticleLoader(t, 20)}</div>`;
        }
        // Single-line sweeping thought mode (rec3 00:26-00:41 & rec1 01:26-02:03) when animated & !rolling
        if (b.animated && !b.rolling && items.length > 0) {
          const steps = items.map(it => it.text).filter(Boolean);
          const activeWindow = Math.max(0.4, dur - 0.42);
          const elapsed = Math.max(0, t - 0.42);
          const slotDur = activeWindow / steps.length;
          const idx = Math.min(steps.length - 1, Math.floor(elapsed / slotDur));
          const slotP = Math.max(0, Math.min(1, (elapsed - idx * slotDur) / Math.max(0.2, slotDur)));
          const isLast = idx === steps.length - 1;
          let maskStyle = '';
          if (slotP < 0.24) {
            const p = (slotP / 0.24) * 115;
            maskStyle = `-webkit-mask-image:linear-gradient(90deg,#000 0%,#000 ${Math.max(0, p - 24).toFixed(1)}%,transparent ${p.toFixed(1)}%);mask-image:linear-gradient(90deg,#000 0%,#000 ${Math.max(0, p - 24).toFixed(1)}%,transparent ${p.toFixed(1)}%);`;
          } else if (!isLast && slotP > 0.80) {
            const q = ((slotP - 0.80) / 0.20) * 115;
            maskStyle = `-webkit-mask-image:linear-gradient(90deg,transparent ${Math.max(0, q - 20).toFixed(1)}%,#000 ${q.toFixed(1)}%,#000 100%);mask-image:linear-gradient(90deg,transparent ${Math.max(0, q - 20).toFixed(1)}%,#000 ${q.toFixed(1)}%,#000 100%);`;
          }
          const activeItem = items[idx] || {};
          const stepIcon = activeItem.kind && activeItem.kind !== 'thought' ? gemStepIcon(activeItem.kind) : '';
          return `<div class="gm-think-line">
            ${gemParticleLoader(t, 20)}
            <div class="gm-think-sweep" style="${maskStyle}">
              ${stepIcon}<span style="${gemShimmerStyle(t)}">${esc(steps[idx])}</span>
            </div>
          </div>`;
        }
        // Rolling multi-tool task window (rec2 02:52-03:36 & rec1 00:53-01:03)
        const activeWindow = Math.max(0.5, dur - 0.42);
        const elapsed = Math.max(0, t - 0.42);
        const revealedCount = b.animated
          ? Math.min(items.length, Math.max(1, Math.floor((elapsed / activeWindow) * (items.length + 0.35)) + 1))
          : items.length;
        const visibleItems = items.slice(Math.max(0, revealedCount - 3), revealedCount);
        const itemsHtml = visibleItems.map((item, vi) => {
          const isOldest = visibleItems.length >= 3 && vi === 0;
          const isNewest = vi === visibleItems.length - 1;
          const rowOp = isOldest ? '0.42' : '1';
          if (item.kind === 'thought') {
            return `<div class="gm-step-thought" style="opacity:${rowOp}">${esc(item.text)}</div>`;
          }
          return `<div class="gm-step-row ${item.muted ? 'is-muted' : ''} ${isNewest ? 'is-active' : ''}" style="opacity:${rowOp}">${gemStepIcon(item.kind)}<span>${esc(item.text)}</span></div>`;
        }).join('');
        return `<div class="gm-steps-running">
          <div class="gm-steps-head">${gemParticleLoader(t, 20)}<span class="gm-shimmer-text" style="${gemShimmerStyle(t)}">${esc(b.summary || '正在深入思考...')}</span>${gi('right', 15)}</div>
          <div class="gm-step-list gm-step-rolling">${itemsHtml}</div>
        </div>`;
      }
      const itemsHtml = items.map(item => {
        if (item.kind === 'thought') {
          return `<div class="gm-step-thought">${esc(item.text)}</div>`;
        }
        return `<div class="gm-step-row ${item.muted ? 'is-muted' : ''} ${item.active ? 'is-active' : ''}">${gemStepIcon(item.kind)}<span>${esc(item.text)}</span></div>`;
      }).join('');
      return `<details class="gm-steps" ${b.open ? 'open' : ''}>
        <summary><span>${esc(b.summary || '已执行工具')}</span>${gi('down', 16)}</summary>
        <div class="gm-step-list">${itemsHtml}</div>
      </details>`;
    }
    case 'doc_card':
      return `<section class="gm-doc ${b.loading ? 'is-loading' : ''}">
        <header class="gm-doc-head">
          <div class="gm-doc-title">${b.loading ? gi('sparkCluster', 16) : ''}<span>${esc(b.title || 'Untitled')}</span></div>
          <div class="gm-doc-tools">
            ${gi('cloudCheck', 17)}${gi('undo', 16)}${gi('redo', 16)}
            <span class="gm-export-pill">${gi('exportDoc', 14)}<span>导出</span>${gi('down', 13)}</span>
            ${gi('share', 16)}${gi('expand', 15)}${gi('close', 16)}
          </div>
        </header>
        <pre class="gm-doc-body">${esc((b.lines || []).join('\n'))}</pre>
        ${b.loading ? '<div class="gm-doc-shimmer" aria-hidden="true"></div>' : '<button class="gm-doc-down" aria-label="滚到底部">' + gi('arrowDown', 15) + '</button>'}
      </section>`;
    case 'image_result':
      return `<figure class="gm-img-card">
        ${b.src ? `<img src="${esc(b.src)}" alt="${esc(b.alt || '')}">` : gemHolidayBotSvg()}
        <div class="gm-img-overlay">
          <span class="gm-img-pill">修改</span>
          <span class="gm-img-circle">${gi('more', 16)}</span>
        </div>
      </figure>`;
    case 'audio_player': {
      const pct = Math.max(0, Math.min(100, Math.round((b.progress ?? 0.02) * 100)));
      return `<section class="gm-audio-card">
        <div class="gm-audio-top">
          <span>${gi('lyrics', 17)}</span>
          <span>${gi('download', 17)}</span>
          <span>${gi('shareUp', 17)}</span>
          <span>${gi('volume', 17)}</span>
        </div>
        <div class="gm-audio-center">
          <button class="gm-audio-play" aria-label="播放音频">${gi('playSolid', 22)}</button>
        </div>
        <div class="gm-audio-foot">
          <div class="gm-audio-time">${esc(b.current ?? '0:00')} / ${esc(b.duration ?? '0:00')}</div>
          <div class="gm-audio-track"><i style="width:${pct}%"></i></div>
        </div>
      </section>`;
    }
    case 'thinking':
      return `<details class="gm-steps" ${b.open ? 'open' : ''}><summary><span>${esc(b.title || '思考过程')}</span>${gi('down', 16)}</summary><div class="gm-step-list"><div class="gm-step-thought">${text}</div></div></details>`;
    case 'code':
      return codeBlock(b.language, b.text, b.outputLines);
    case 'web_search':
    case 'file_chip':
    case 'alert_banner':
      return sharedCardBlock(b);
    default:
      return `<p>${text}</p>`;
  }
}

function gemHeader(s) {
  const animT = Number.isFinite(s.animT) ? s.animT : 0;
  if (s.view === 'agent') {
    const statusText = s.agentStatus ?? (s.sub === 'processing' ? '正在处理' : '');
    const pulseScale = statusText ? (1 + 0.06 * Math.sin(animT * 3.4)).toFixed(3) : '1';
    const glowPx = statusText ? (16 + 10 * (0.5 + 0.5 * Math.sin(animT * 3.4))).toFixed(1) : '0';
    return `<header class="gm-header gm-header-agent">
      ${s.narrow ? `<button data-action="sidebar" aria-label="显示侧栏">${gi('menu', 22)}</button>` : '<span></span>'}
    </header>
    <div class="gm-agent-scrim">
      <div class="gm-agent-star ${statusText ? 'is-processing' : ''}" style="transform:scale(${pulseScale});filter:drop-shadow(0 0 ${glowPx}px rgba(102,157,246,.55))">${gi('gemini4', s.narrow ? 46 : 52)}</div>
      ${statusText ? `<div class="gm-agent-status">${esc(statusText)}${gi('down', 14)}</div>` : ''}
    </div>`;
  }

  if (s.view === 'welcome') {
    return `<header class="gm-header gm-header-welcome">
      ${s.narrow ? `<button data-action="sidebar" aria-label="显示侧栏">${gi('menu', 22)}</button>${gemModelButton(s, 'top')}` : ''}
      <div class="gm-head-right">
        <span class="gm-download-pill">${gi('download', 14)}<span>下载应用</span></span>
        <span class="gm-head-icon">${gi('tempChat', 19)}</span>
      </div>
    </header>`;
  }

  // Unified Chat + Tool Stream header
  const isToolStream = s.sub === 'thinking' || s.sub === 'done';
  const running = s.sub === 'thinking';
  return `<header class="gm-header ${isToolStream ? 'gm-header-task' : ''}">
    ${s.narrow ? `<button data-action="sidebar" aria-label="显示侧栏">${gi('menu', 22)}</button>${gemModelButton(s, 'top')}` : ''}
    <div class="gm-head-right">
      ${s.narrow ? `<button data-action="welcome" aria-label="新对话">${gi('new', 20)}</button>` : ''}
      ${isToolStream
        ? `${s.narrow ? `<span class="gm-comp-icon">${gi('computer', 16)}</span>` : `<span class="gm-comp-pill">${gi('computer', 16)}<span>计算机</span>${gi('down', 14)}</span>`}<span class="gm-done-pill">${running ? '执行中' : '完成'}</span>`
        : ''}
      ${gi('dots', 20)}
    </div>
  </header>`;
}

function gemWelcome(s) {
  const mode = s.mode === 'task' ? 'task' : 'chat';
  const cfg = geminiWelcomeData[mode];
  const title = s.welcomeTitle ?? cfg.title;
  const suggestions = s.welcomeSuggestions ?? cfg.suggestions;

  return `<div class="gm-welcome ${mode === 'task' ? 'gm-welcome-task' : ''}">
    <div class="gm-glow" aria-hidden="true"></div>
    <div class="gm-welcome-inner">
      ${s.narrow ? `<div class="gm-welcome-star">${gi('gemini4', 28)}</div>` : ''}
      <h1>${esc(title)}</h1>
      ${s.narrow ? '' : gemComposer(s, { placeholder: cfg.placeholder })}
      ${s.narrow ? '' : `<div class="gm-mode-toggle">
        <button data-action="mode-chat" aria-pressed="${mode === 'chat'}">对话</button>
        <button data-action="mode-task" aria-pressed="${mode === 'task'}">任务</button>
      </div>`}
      ${suggestions.length ? `<div class="gm-welcome-sugs">${suggestions.map(item => `<button data-action="draft">${gi('pencil', 15)}<span>${esc(item)}</span></button>`).join('')}</div>` : ''}
    </div>
    ${s.narrow ? `<footer class="gm-footer gm-footer-welcome">
      <div class="gm-mode-toggle">
        <button data-action="mode-chat" aria-pressed="${mode === 'chat'}">对话</button>
        <button data-action="mode-task" aria-pressed="${mode === 'task'}">任务</button>
      </div>
      ${gemComposer(s, { placeholder: cfg.placeholder })}
    </footer>` : ''}
  </div>`;
}

function gemAgentView(s) {
  const messages = s.messages ?? (s.sub === 'processing' ? geminiAgentThinking : geminiAgentMessages);
  const isProc = s.sub === 'processing';
  const body = messages.map(m => {
    if (m.role === 'timestamp') {
      return `<div class="gm-agent-time">${esc(m.text)}</div>`;
    }
    if (m.role === 'user') {
      return `<div class="gm-agent-user">${rich(m.content)}</div>`;
    }
    const cards = m.cards ?? [{ blocks: m.blocks ?? [{ type: 'p', text: m.content }] }];
    return `<div class="gm-agent-group">${cards.map(card => `
      <div class="gm-agent-row">
        <div class="gm-agent-card ${card.thinking ? 'is-thinking' : ''}">${(card.blocks || []).map(gemBlock).join('')}</div>
        ${card.showActions && !s.narrow ? `<div class="gm-agent-side-actions">${gi('reply', 17)}${gi('more', 17)}</div>` : ''}
      </div>`).join('')}</div>`;
  }).join('');

  return `<div class="gm-scroll gm-scroll-agent" data-scroll><div class="gm-agent-col">${body}</div></div>
    <footer class="gm-footer gm-footer-agent">
      ${gemComposer(s, { placeholder: s.narrow ? '输入 @ 体验更多功能' : '问问 Gemini', agent: true, streaming: isProc })}
    </footer>`;
}

function gemChatMessages(s) {
  if (s.messages) return s.messages;
  switch (s.sub) {
    case 'thinking': return geminiChatThinking;
    case 'audio': return geminiChatAudio;
    case 'deep': return geminiChatDeep;
    default: return geminiChatDone;
  }
}

function gemini(s) {
  if (s.view === 'welcome') {
    return `<div class="app gemini gm-is-welcome ${s.narrow ? 'gm-narrow' : ''}">${s.narrow ? '' : gemSidebar(s)}<main>${gemHeader(s)}${gemWelcome(s)}</main></div>`;
  }
  if (s.view === 'agent') {
    return `<div class="app gemini gm-is-agent ${s.narrow ? 'gm-narrow' : ''}">${s.narrow ? '' : gemSidebar(s)}<main>${gemHeader(s)}${gemAgentView(s)}</main></div>`;
  }

  const messages = gemChatMessages(s);
  const animT = Number.isFinite(s.animT) ? s.animT : 0;
  const animDur = Number.isFinite(s.animDur) ? s.animDur : 2.4;
  const streamProgress = Number.isFinite(s.streamProgress) ? s.streamProgress : 1.0;
  const lastMsg = messages[messages.length - 1] || {};
  const isStreaming = Boolean(s.streaming ?? lastMsg.streaming) || streamProgress < 0.999;
  const showAnswerNow = Boolean(s.answerNow ?? lastMsg.answerNow) && (!Number.isFinite(s.animT) || animT >= 0.45);
  const isToolStream = s.sub === 'thinking' || s.sub === 'done';
  const placeholder = isToolStream ? '接着提问' : '问问 Gemini';

  const body = messages.map((m, mi) => {
    if (m.role === 'user') {
      return `<div class="gm-bubble">${rich(m.content)}</div>`;
    }
    const blocks = m.blocks ?? [{ type: 'p', text: m.content }];
    const isLastAssistant = mi === messages.length - 1;
    const activeStream = isLastAssistant && streamProgress < 0.999;
    const hideActions = Boolean(m.streaming) || streamProgress < 0.95;
    const renderedBlocks = activeStream
      ? gemRenderStreamingBlocks(blocks, streamProgress, animT)
      : blocks.map(b => gemBlock(b, animT, animDur)).join('');
    return `<article>${renderedBlocks}${hideActions ? '' : `<div class="gm-actions">${['up', 'dislike', 'again', 'copy', 'more'].map(icon => gi(icon, 18)).join('')}</div>`}</article>`;
  }).join('');

  const answerNowOp = Number.isFinite(s.animT) ? Math.min(1, Math.max(0, (animT - 0.45) / 0.25)).toFixed(2) : '1';
  return `<div class="app gemini ${isToolStream ? 'gm-is-task' : ''} ${s.narrow ? 'gm-narrow' : ''}">
    ${s.narrow ? '' : gemSidebar(s)}
    <main>
      ${gemHeader(s)}
      <div class="gm-scroll" data-scroll><div class="gm-col">${body}</div></div>
      <footer class="gm-footer">
        ${showAnswerNow ? `<button class="gm-answer-now" data-action="answer-now" style="opacity:${answerNowOp}">立即回答</button>` : ''}
        ${gemComposer(s, { placeholder, streaming: isStreaming })}
        <small>Gemini 是一款 AI 工具，其回答未必正确无误。</small>
      </footer>
    </main>
  </div>`;
}
