function esc(value) {
  return String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

function rich(text) {
  return esc(text)
    .replace(/\n/g, '<br>')
    .replace(/`([^`]+)`/g, '<code class="gm-inline-code">$1</code>')
    .replace(/\[\[gmail:([^\]]+)\]\]/g, (_, label) => `<span class="gm-mail-link">${gi('gmailM', 15)}<span>${label}</span></span>`)
    .replace(/\[\[([^\]]+)\]\]/g, '<span class="gm-cite">$1</span>')
    .replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
}

function codeBlock(language, text, outputLines) {
  const tokens = /(#.*|\/\/.*)|("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|\b(import|from|as|in|if|else|for|while|def|print|return|function|const|let|var|true|false|class|new|await|async)\b|\b(\d+(?:\.\d+)?)\b/g;
  const source = String(text ?? '');
  let html = '', last = 0;
  for (const match of source.matchAll(tokens)) {
    const kind = match[1] ? 'comment' : match[2] ? 'str' : match[3] ? 'kw' : 'num';
    html += esc(source.slice(last, match.index)) + `<span class="${kind}">${esc(match[0])}</span>`;
    last = match.index + match[0].length;
  }
  const out = Array.isArray(outputLines) && outputLines.length
    ? `<div class="v-code-out">${esc(outputLines.join('\n'))}</div>`
    : '';
  return `<section class="v-code"><header>${esc(language)}<button data-action="copy">复制代码</button></header><pre>${html}${esc(source.slice(last))}</pre>${out}</section>`;
}

function sharedCardBlock(b) {
  switch (b.type) {
    case 'image_result':
      return `<figure class="v-card-img">${b.src ? `<img src="${esc(b.src)}" alt="${esc(b.alt || b.prompt || '')}">` : ''}<figcaption><span>${esc(b.modelLabel || 'Nano Banana')} · ${esc(b.aspectLabel || '16:9')}</span><span>${esc(b.prompt || '')}</span></figcaption></figure>`;
    case 'audio_player': {
      const bars = [35,62,48,88,72,96,54,82,66,92,44,78,86,60,74,90,50,68,80,42,64,52];
      return `<section class="v-card-audio">
        <div class="v-card-audio-head"><span class="v-card-audio-play">▶</span><div class="v-card-audio-meta"><b>${esc(b.title || '已生成语音')}</b><small>${esc(b.voiceLabel || 'Neural TTS')} · ${esc(b.duration || '0:05')}</small></div></div>
        <div class="v-card-audio-bars">${bars.map(h => `<i style="height:${h}%"></i>`).join('')}</div>
        ${b.scriptPreview ? `<div class="v-card-audio-script">“${esc(b.scriptPreview)}”</div>` : ''}
      </section>`;
    }
    case 'web_search':
      return `<section class="v-card-search"><div class="v-card-search-q">🔍 <span>${esc(b.query || '')}</span></div><div class="v-card-pills">${(b.sources || []).map(src => `<span>${esc(src)}</span>`).join('')}</div></section>`;
    case 'file_chip':
      return `<div class="v-card-chip"><span>📄 ${esc(b.filename || '')}</span><small>${esc(b.meta || '')}</small></div>`;
    case 'alert_banner':
      return `<section class="v-card-alert"><b>${esc(b.title || '')}</b><p>${rich(b.body || '')}</p></section>`;
    case 'quote':
      return `<blockquote class="v-md-quote">${rich(b.text || '')}</blockquote>`;
    case 'table': {
      const headers = Array.isArray(b.headers) ? b.headers : [];
      const rows = Array.isArray(b.rows) ? b.rows : [];
      const ths = headers.map(h => `<th>${rich(h)}</th>`).join('');
      const trs = rows.map(r => `<tr>${(Array.isArray(r) ? r : []).map(c => `<td>${rich(c)}</td>`).join('')}</tr>`).join('');
      return `<div class="v-md-table-wrap"><table class="v-md-table"><thead><tr>${ths}</tr></thead><tbody>${trs}</tbody></table></div>`;
    }
    default:
      return '';
  }
}

(() => {
  const root = document.getElementById('screen');
  const params = new URLSearchParams(location.search);
  const initial = {
    app: params.get('app'),
    view: params.get('view'),
    account: params.get('account'),
    mode: params.get('mode'),
    sub: params.get('sub'),
    model: params.get('model'),
    effort: params.get('effort'),
    menu: params.get('menu') === '1',
    draft: params.get('draft'),
    scroll: params.has('scroll') ? (isNaN(Number(params.get('scroll'))) ? params.get('scroll') : Number(params.get('scroll'))) : undefined,
    narrow: params.has('narrow') ? params.get('narrow') === '1' : undefined,
    theme: params.get('theme') || (params.get('light') === '1' ? 'light' : 'dark'),
    clean: params.get('clean') === '1'
  };
  let state, generation = 0;

  function options(id, field, values) {
    document.getElementById(id).innerHTML = Object.entries(values).map(([value, label]) =>
      `<button data-field="${field}" data-value="${value}" aria-pressed="${value === String(state[field])}">${label}</button>`).join('');
  }

  function controls() {
    const gpt = state.app === 'chatgpt';
    const gem = state.app === 'gemini';
    options('apps', 'app', Object.fromEntries(Object.entries(previewApps).map(([k, v]) => [k, v.name])));
    options('views', 'view', previewApps[state.app].views);
    options('widths', 'narrow', { true: '窄屏', false: '宽屏' });

    if (gpt) {
      options('account', 'account', { guest: '访客', member: '登录态' });
      options('themes', 'theme', { dark: '深色', light: '浅色' });
    } else if (gem) {
      if (state.view === 'chat') {
        options('account', 'sub', { thinking: '动态思考', done: '工具完成', deep: '深度回答', audio: '音频生成' });
      } else if (state.view === 'agent') {
        options('account', 'sub', { processing: '思考处理中', idle: '完成对话' });
      } else {
        options('account', 'mode', { chat: '对话模式', task: '任务模式' });
      }
      options('themes', 'effort', { low: '强度:低(隐藏)', medium: '强度:中', high: '强度:高' });
    } else {
      options('account', 'account', {});
      options('themes', 'theme', {});
    }

    const { app, view, theme, account, narrow, mode, sub, model, effort } = state;
    const query = new URLSearchParams({
      app,
      view,
      narrow: Number(narrow),
      ...(gpt ? { theme, account } : {}),
      ...(gem ? { model, effort, ...(mode ? { mode } : {}), ...(sub ? { sub } : {}) } : {})
    });
    document.getElementById('capture').href = `?${query}&clean=1`;
  }

  function normalizeEffort(raw, fallback) {
    if (raw === 'low' || raw === 'medium' || raw === 'high') return raw;
    if (raw === '低' || raw === 'none') return 'low';
    if (raw === '中') return 'medium';
    if (raw === '高') return 'high';
    return fallback ?? 'high';
  }

  // Each call is a complete frame, independent of the last call. Only preview clicks merge state.
  window.renderState = function renderState(frame = {}) {
    const id = ++generation;
    const app = Object.hasOwn(previewApps, frame.app) ? frame.app : 'gemini';
    const config = previewApps[app];
    const view = Object.hasOwn(config.views, frame.view) ? frame.view : Object.keys(config.views)[0];
    const account = ['member', 'guest'].includes(frame.account) ? frame.account : view === 'code' ? 'member' : 'guest';
    const defaultSub = view === 'chat' ? 'thinking' : view === 'agent' ? 'processing' : '';
    const sub = frame.sub ?? defaultSub;
    const mode = frame.mode === 'task' ? 'task' : 'chat';
    const defaultNarrow = config.defaultNarrow ?? (innerWidth < 820);
    const narrow = frame.narrow ?? initial.narrow ?? defaultNarrow;

    state = {
      ...frame,
      app,
      view,
      account,
      mode,
      sub,
      user: frame.user ?? config.user,
      model: frame.model || config.model,
      effort: normalizeEffort(frame.effort, config.effort),
      menu: Boolean(frame.menu),
      narrow,
      clean: frame.clean ?? initial.clean,
      theme: app === 'chatgpt' && frame.theme === 'light' ? 'light' : 'dark',
      draft: String(frame.draft ?? '')
    };
    window.__VSTRUC_STATE__ = state;
    document.body.classList.toggle('clean', state.clean);
    root.classList.toggle('compact', state.narrow);
    root.classList.toggle('light-code', state.theme === 'light');
    root.style.setProperty('--preview-width', config.width + 'px');
    if (!state.clean) controls();

    const visible = { ...state };
    if (Number.isFinite(state.typed)) {
      const graphemes = new Intl.Segmenter('zh', { granularity: 'grapheme' }).segment(state.draft);
      visible.draft = Array.from(graphemes, g => g.segment).slice(0, Math.max(0, state.typed)).join('');
    }
    root.innerHTML = window[app](visible);

    // Measure exact composer & draft caret coordinates and optionally draw crisp simulated caret
    function syncCaretAndMeasure() {
      root.querySelectorAll('.v-caret').forEach(el => el.remove());
      const draftEl = root.querySelector('[data-draft]');
      const composerEl = draftEl ? (draftEl.closest('.gm-pill, .cl-box, .gp-compose') || draftEl) : null;
      if (draftEl && draftEl.tagName === 'TEXTAREA') {
        const csPre = getComputedStyle(draftEl);
        const maxH = parseFloat(csPre.maxHeight) || 124;
        const minH = parseFloat(csPre.minHeight) || 32;
        draftEl.style.height = 'auto';
        const targetH = Math.max(minH, Math.min(draftEl.scrollHeight, maxH));
        draftEl.style.height = `${targetH}px`;
        draftEl.scrollTop = draftEl.scrollHeight;
      }
      const toBox = el => {
        if (!el) return null;
        const r = el.getBoundingClientRect();
        return { x: r.left, y: r.top, w: r.width, h: r.height };
      };
      const draftBox = toBox(draftEl);
      const composerBox = toBox(composerEl);
      let caret = null;
      if (draftEl && draftBox) {
        const cs = getComputedStyle(draftEl);
        const padL = parseFloat(cs.paddingLeft) || 0;
        const padT = parseFloat(cs.paddingTop) || 0;
        const fontSize = parseFloat(cs.fontSize) || 15;
        const lineHeight = parseFloat(cs.lineHeight) || fontSize * 1.4;
        const textVal = String(visible.draft ?? '');
        let cx = draftBox.x + padL + 1;
        let cy = draftBox.y + padT;
        if (draftEl.tagName === 'TEXTAREA') {
          // Exact pixel-accurate wrapped caret measurement using a hidden mirror DOM element
          const mirror = document.createElement('div');
          mirror.style.position = 'fixed';
          mirror.style.visibility = 'hidden';
          mirror.style.pointerEvents = 'none';
          mirror.style.left = `${draftBox.x}px`;
          mirror.style.top = `${draftBox.y}px`;
          mirror.style.width = `${draftBox.w}px`;
          mirror.style.boxSizing = cs.boxSizing;
          mirror.style.padding = cs.padding;
          mirror.style.border = cs.border;
          mirror.style.font = cs.font;
          mirror.style.fontFamily = cs.fontFamily;
          mirror.style.fontSize = cs.fontSize;
          mirror.style.fontWeight = cs.fontWeight;
          mirror.style.lineHeight = cs.lineHeight;
          mirror.style.letterSpacing = cs.letterSpacing;
          mirror.style.whiteSpace = 'pre-wrap';
          mirror.style.overflowWrap = cs.overflowWrap || 'anywhere';
          mirror.style.wordBreak = cs.wordBreak || 'break-word';
          mirror.textContent = textVal;
          const probe = document.createElement('span');
          probe.textContent = '\u200b';
          mirror.appendChild(probe);
          document.body.appendChild(mirror);
          const pr = probe.getBoundingClientRect();
          document.body.removeChild(mirror);
          cx = Math.min(Math.max(pr.left, draftBox.x + padL), draftBox.x + draftBox.w - 3);
          const rawCy = pr.top - draftEl.scrollTop + (Math.max(0, pr.height - fontSize * 1.15) * 0.5);
          cy = Math.min(Math.max(rawCy, draftBox.y + padT), draftBox.y + draftBox.h - fontSize * 1.18);
        } else {
          const canvas = syncCaretAndMeasure._c || (syncCaretAndMeasure._c = document.createElement('canvas'));
          const ctx = canvas.getContext('2d');
          ctx.font = `${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`;
          const textW = ctx.measureText(textVal).width;
          const innerW = Math.max(40, draftBox.w - padL - (parseFloat(cs.paddingRight) || 0));
          cx = draftBox.x + padL + Math.min(textW, innerW - 2) + 1;
          cy = draftBox.y + (draftBox.h - fontSize * 1.15) * 0.5;
        }
        caret = { x: cx, y: cy, h: fontSize * 1.18 };
        if (state.showCaret) {
          const caretEl = document.createElement('i');
          caretEl.className = 'v-caret';
          caretEl.style.left = `${cx}px`;
          caretEl.style.top = `${cy}px`;
          caretEl.style.height = `${caret.h}px`;
          caretEl.style.color = cs.color;
          root.appendChild(caretEl);
        }
      }
      window.__VSTRUC_METRICS__ = {
        width: window.innerWidth,
        height: window.innerHeight,
        composer: composerBox,
        draft: draftBox,
        caret
      };
      return window.__VSTRUC_METRICS__;
    }
    window.__VSTRUC_MEASURE__ = syncCaretAndMeasure;

    const scroller = root.querySelector('[data-scroll]');
    function position() {
      if (!scroller || generation !== id) return;
      const anchor = scroller.querySelector('[data-anchor]');
      if (state.scroll === 'bottom') scroller.scrollTop = scroller.scrollHeight;
      else if (Number.isFinite(state.scroll)) scroller.scrollTop = state.scroll;
      else if (anchor && state.scroll !== 'top') {
        scroller.scrollTop += anchor.getBoundingClientRect().top - scroller.getBoundingClientRect().top - Number(anchor.dataset.anchor);
      }
    }
    position();
    return window.__VSTRUC_READY__ = document.fonts.ready.then(() => new Promise(resolve => {
      requestAnimationFrame(() => {
        position();
        syncCaretAndMeasure();
        requestAnimationFrame(() => {
          syncCaretAndMeasure();
          resolve(id === generation);
        });
      });
    }));
  };

  document.getElementById('controls').addEventListener('click', e => {
    const button = e.target.closest('button');
    if (!button) return;
    const { field, value } = button.dataset;
    if (field === 'app') return renderState({ app: value, narrow: previewApps[value].defaultNarrow ?? state.narrow });
    const next = { ...state, [field]: field === 'narrow' ? value === 'true' : value, menu: false };
    if (field === 'view') {
      delete next.messages;
      delete next.scroll;
      delete next.sub;
      delete next.selected;
      if (value === 'code') next.account = 'member';
      if (value === 'welcome') next.account = 'guest';
    }
    if (field === 'sub' || field === 'mode') {
      delete next.messages;
      delete next.scroll;
    }
    renderState(next);
  });

  root.addEventListener('input', e => {
    if (e.target.matches('[data-draft]')) {
      state.draft = e.target.value;
      delete state.typed;
      const pill = e.target.closest('.gm-pill');
      if (pill) pill.classList.toggle('has-draft', state.draft.trim().length > 0);
    }
  });

  root.addEventListener('click', async e => {
    const button = e.target.closest('[data-action]');
    if (!button) {
      if (state.menu && !e.target.closest('.gm-model-menu')) {
        renderState({ ...state, menu: false });
      }
      return;
    }
    switch (button.dataset.action) {
      case 'sidebar': renderState({ ...state, narrow: !state.narrow, menu: false }); break;
      case 'toggle-model-menu': renderState({ ...state, menu: !state.menu }); break;
      case 'pick-model': renderState({ ...state, model: button.dataset.model, menu: true }); break;
      case 'pick-effort': renderState({ ...state, effort: button.dataset.effort, menu: false }); break;
      case 'welcome':
      case 'chat':
      case 'agent':
        renderState({ ...state, view: button.dataset.action, messages: undefined, scroll: undefined, sub: undefined, draft: '', menu: false });
        break;
      case 'mode-chat':
        renderState({ ...state, view: 'welcome', mode: 'chat', messages: undefined, scroll: undefined, menu: false });
        break;
      case 'mode-task':
        renderState({ ...state, view: 'welcome', mode: 'task', messages: undefined, scroll: undefined, menu: false });
        break;
      case 'answer-now':
        renderState({ ...state, view: 'chat', sub: 'done', messages: undefined, scroll: undefined, menu: false });
        break;
      case 'history': {
        const idx = Number(button.dataset.index);
        if (idx === 0) renderState({ ...state, view: 'chat', sub: 'done', selected: 0, messages: undefined, scroll: undefined, menu: false });
        else if (idx === 1) renderState({ ...state, view: 'chat', sub: 'audio', selected: 1, messages: undefined, scroll: undefined, menu: false });
        else renderState({ ...state, view: 'chat', sub: 'deep', selected: idx, messages: undefined, scroll: undefined, menu: false });
        break;
      }
      case 'bottom': {
        const area = root.querySelector('[data-scroll]');
        if (area) area.scrollTop = area.scrollHeight;
        break;
      }
      case 'draft': {
        const field = root.querySelector('[data-draft]');
        if (field) {
          field.value = button.textContent.trim();
          field.dispatchEvent(new Event('input', { bubbles: true }));
          field.focus();
        }
        break;
      }
      case 'copy': {
        const pre = button.closest('.v-code').querySelector('pre');
        try { await navigator.clipboard.writeText(pre.textContent); button.textContent = '已复制'; }
        catch { window.getSelection().selectAllChildren(pre); button.textContent = '已选中'; }
        break;
      }
    }
  });

  renderState({ ...initial, ...window.__VSTRUC_STATE__ });
})();
