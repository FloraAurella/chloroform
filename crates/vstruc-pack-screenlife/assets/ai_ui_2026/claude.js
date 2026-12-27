function claude(s = {}) {
  const chat = s.view === 'chat';
  const user = s.user ?? 'qxc';
  const history = s.history ?? [
    { title: '3d-sandbox', items: ['1', '3d-sandbox'] },
    { title: '3dbox', items: ['Project progress and sandbox bugs'] },
    { title: 'ccw', items: ['ccw.site anti-scraping test', 'ccw'] },
    { title: 'kotoba_ai_chatbox', items: ['kotoba_ai_chatbox'] },
    { title: 'sprig', items: ['sprig', '前端界面规划'] }
  ];
  const messages = s.messages ?? [
    { role: 'user', content: '帮我核对北站的监控时间，整理一份时间线，附上校正时间的代码。' },
    { role: 'assistant', blocks: [
      { type: 'thinking', title: 'Thinking · 2.4s', open: true, text: '用列车前灯越过站台标线的同一帧，对齐两台摄像机的时间戳。' },
      { type: 'p', text: '北站 3 号机的时钟**慢了 4 分钟**。列车进站时，监控画面显示 21:14:11，站台记录为 21:18:11。' },
      { type: 'artifact', title: '北站 · 监控时间线核验', text: '**3 号机时间 → 校正时间**\n21:10:06 → 21:14:06　站台广播响起\n21:14:11 → 21:18:11　列车前灯越过标线\n21:14:43 → 21:18:43　首节车厢开门' },
      { type: 'p', text: '保留原始时间戳，另外生成一列校正时间，方便回查。' },
      { type: 'code', language: 'python', text: 'from datetime import timedelta\n\ndef station_time(camera_time):\n    return camera_time + timedelta(minutes=4)' }
    ] }
  ];

  const paths = {
    panel: 'M4.1 3h11.8A2.1 2.1 0 0 1 18 5.1v9.8a2.1 2.1 0 0 1-2.1 2.1H4.1A2.1 2.1 0 0 1 2 14.9V5.1A2.1 2.1 0 0 1 4.1 3ZM6 7.5v5',
    back: 'M12.75 4.5 7.25 10l5.5 5.5',
    chats: 'M5.9 14.8H2l1.65-3A6.75 6.75 0 1 1 15.2 5M17.6 15.8l1 2.3h-4.5a4.45 4.45 0 1 1 3.5-2.3Z',
    code: 'm6 6-4 4 4 4m8-8 4 4-4 4m-3-11L9 17',
    plus: 'M10 3.5v13M3.5 10h13',
    search: 'M15.2 9A6.2 6.2 0 1 1 2.8 9a6.2 6.2 0 1 1 12.4 0Zm-1.7 4.5 3.7 3.7',
    artifacts: 'm8.8 5.5.1-1.9a2 2 0 0 1 2.2-1.8l5.3.5a2 2 0 0 1 1.8 2.2l-.8 8.1a2 2 0 0 1-2.2 1.8l-3.7-.4M3.5 6.1l5.1-.5a2 2 0 0 1 2.2 1.8l.8 8a2 2 0 0 1-1.8 2.2l-5.1.5a2 2 0 0 1-2.2-1.8l-.8-8a2 2 0 0 1 1.8-2.2Z',
    plug: 'm3 17 3.1-3.1m5.4-8.5 2.7-2.7m.5 6 2.7-2.7M9.3 4.5l6.3 6.3-3.4 3.4a4.45 4.45 0 0 1-6.3-6.3Z',
    down: 'm5.6 7.9 4.4 4.2 4.4-4.2',
    up: 'M10 17V3.5M4.5 9 10 3.5 15.5 9',
    warning: 'M8.6 4.3a1.65 1.65 0 0 1 2.8 0l6.3 10.1a1.6 1.6 0 0 1-1.4 2.4H3.7a1.6 1.6 0 0 1-1.4-2.4ZM10 8.1v2.6m0 2.5v.15',
    local: 'M4 12.6V6a1.5 1.5 0 0 1 1.5-1.5h9A1.5 1.5 0 0 1 16 6v6.6m-14 0h16v2.2a1.7 1.7 0 0 1-1.7 1.7H3.7A1.7 1.7 0 0 1 2 14.8Z',
    document: 'M5 2h7l4 4v11a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V3a1 1 0 0 1 1-1Zm6.5.5V7h4M7 10.5h6m-6 3h4'
  };
  function icon(name, size = 18) {
    const shape = name === 'more'
      ? [5, 10, 15].map(x => `<circle cx="${x}" cy="10" r="1.35" stroke="none" fill="currentColor"/>`).join('')
      : `<path d="${paths[name]}"/>`;
    return `<svg width="${size}" height="${size}" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="1.42" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${shape}</svg>`;
  }

  // Fixed welcome lettering: use custom serif heading when provided, else iconic desktop face.
  const greeting = s.welcomeTitle
    ? `<h1 class="cl-greeting" style="font:400 32px/1.25 Georgia,'Songti SC',serif;color:#ecebe5;letter-spacing:-0.01em">${esc(s.welcomeTitle)}</h1>`
    : `<h1 class="cl-greeting" aria-label="What’s up next?">
    <svg viewBox="36 24 1412 195" fill="currentColor" fill-rule="evenodd" aria-hidden="true">
      <path d="M36 29h51v6q-18 1-16 9l27 100 39-112h5l36 112 34-100q3-8-20-9v-6h47v6q-13 1-17 11l-43 128h-5l-36-115-41 115h-5L55 47q-3-11-19-12Z"/>
      <path d="M245 172v-6q16-2 16-7V49q0-7-15-7v-5l26-13h4v61q20-18 38-18 27 0 27 29v63q0 5 15 7v6h-45v-6q15-2 15-7v-61q0-19-18-19-15 0-32 12v68q0 5 15 7v6Z"/>
      <path d="M433 108V95q0-21-23-21-24 0-20 26-14 4-15-6 0-19 36-26 36-3 36 28v54q0 16 16 15v6q-27 9-29-12-18 16-36 16-27 0-27-26 0-28 62-41Zm0 8q-47 9-47 29 0 19 19 19 15 0 28-12Z"/>
      <path d="M465 80v-5q17-7 24-26h6v20h25v11h-25v65q0 22 28 18v7q-43 15-43-22V80Z"/>
      <path d="M537 66q17-8 18-20-18 4-18-10 0-12 12-12 14 0 14 16 0 22-26 32Z"/>
      <path d="M635 100h-6q-6-26-30-26-18 0-18 16c0 23 59 15 59 53q0 31-39 32-20 0-35-10v-28h7q8 30 31 30 22 0 22-18c0-28-58-16-58-54q0-28 36-28 18 0 31 7Z"/>
      <path d="M689 82v-6l26-9h4v72q0 23 20 23 13 0 30-13V89q0-5-15-7v-6l26-9h4v83q0 8 15 9v6l-27 9h-3v-18q-20 19-38 19-27 0-27-32V89q0-5-15-7Z"/>
      <path d="M806 219v-6q15-2 15-7V90q0-6-15-7v-6l26-10h4v15q17-15 35-15 43 1 43 50 0 55-53 58-15 0-25-6v37q0 5 16 7v6Zm30-63q10 10 26 10 36 0 36-45 0-42-36-42-14 0-26 10Z"/>
      <path d="M964 172v-6q16-2 16-7V90q0-6-15-7v-6l26-10h4v18q20-18 38-18 27 0 27 29v63q0 5 15 7v6h-45v-6q15-2 15-7v-61q0-19-18-19-15 0-32 12v68q0 5 15 7v6Z"/>
      <path d="M1100 115q-1 46 38 46 19 0 31-15l5 5q-17 24-42 24-48 0-48-53 0-53 47-55 42 0 42 48Zm0-8h56q0-32-26-32-24 0-30 32Z"/>
      <path d="M1181 69h46v6q-16 1-12 7l21 28 22-28q5-6-10-7v-6h38v6q-10 0-18 8l-27 33 31 41q6 8 15 9v6h-46v-6q16-1 11-8l-22-30-24 30q-5 7 13 8v6h-40v-6q10 0 17-8l29-36-30-40q-5-7-14-7Z"/>
      <path d="M1295 80v-5q17-7 24-26h6v20h25v11h-25v65q0 22 28 18v7q-43 15-43-22V80Z"/>
      <path d="M1400 100q32-11 32-37 0-27-26-27-29 0-25 29-17 5-17-8 0-27 42-29 42 0 42 35 0 33-39 49l-1 20h-7Z"/><circle cx="1404" cy="160" r="11.5"/>
    </svg></h1>`;
  const mascot = `<svg class="cl-mascot" viewBox="0 0 12 8" aria-hidden="true">
    <path fill="#d87656" d="M2 0h8v2h2v2h-2v4H9V6H8v2H7V6H5v2H4V6H3v2H2V4H0V2h2Z"/>
    <path d="M3 1h1v1H3zm5 0h1v1H8z"/></svg>`;
  const navigation = `<div class="cl-nav">
    ${s.hideTrafficLights ? '' : '<div class="cl-lights" aria-hidden="true"><i></i><i></i><i></i></div>'}
    <button aria-label="Toggle sidebar" data-action="sidebar">${icon('panel')}</button>
    <button aria-label="Back" disabled>${icon('back')}</button>
    <button class="cl-flip" aria-label="Forward" disabled>${icon('back')}</button>
  </div>`;
  const sidebar = () => `<aside class="cl-sidebar">
    <div class="cl-top">${navigation}<div class="cl-modes">
      <button aria-label="Chat">${icon('chats')}</button><button aria-label="Code" aria-pressed="true">${icon('code')}</button>
    </div></div>
    <nav>${[['plus', 'New'], ['search', 'Search'], ['artifacts', 'Artifacts'], ['plug', 'Plugins'], ['more', 'More']].map(([key, label]) =>
      `<button ${key === 'plus' ? `data-action="welcome" aria-current="${!chat}"` : ''}>${icon(key)}${label}</button>`).join('')}
    </nav>
    <div class="cl-projects">${history.map(group => `<details open>
      <summary><span>${esc(group.title)}</span>${icon('down', 13)}</summary>
      ${group.items.map(item => `<button>${esc(item)}</button>`).join('')}
    </details>`).join('')}</div>
    <button class="cl-user"><b>${esc(Array.from(user)[0]?.toUpperCase() ?? '')}</b><span>${esc(user)}</span>${icon('down', 14)}</button>
  </aside>`;

  function block(b) {
    const { type, text = '', title, open, language, outputLines } = b;
    if (type === 'code') return codeBlock(language || 'text', text, outputLines);
    if (type === 'image_result' || type === 'audio_player' || type === 'web_search' || type === 'file_chip' || type === 'alert_banner') {
      return sharedCardBlock(b);
    }
    if (type === 'heading') return `<h3 style="font-size:15.5px;font-weight:600;margin:14px 0 6px;color:#ecebe5">${rich(text)}</h3>`;
    if (type === 'ul' || type === 'ol') {
      return `<${type} style="padding-left:20px;margin:8px 0">${(b.items || []).map(it => `<li style="margin:4px 0">${rich(it)}</li>`).join('')}</${type}>`;
    }
    if (type === 'thinking' || type === 'artifact') {
      const file = type === 'artifact';
      return `<details class="cl-${type}"${open ? ' open' : ''}>
        <summary>${file ? icon('document', 22) : ''}<span>${esc(title || (file ? 'Artifact' : 'Thinking'))}${file ? '<small>Artifact · Document</small>' : ''}</span>${icon('down', 15)}</summary>
        <p>${rich(text)}</p></details>`;
    }
    return `<p>${rich(text)}</p>`;
  }
  function message({ role, content, blocks }) {
    return `<article class="${role === 'user' ? 'cl-request' : 'cl-answer'}">${content ? `<p>${rich(content)}</p>` : ''}${(blocks || []).map(block).join('')}</article>`;
  }
  const composer = `<div class="cl-compose">
    <div class="cl-box">${chat ? '' : mascot}
      <textarea data-draft aria-label="Message Claude" placeholder="${chat ? 'Reply to Claude…' : 'Describe a task or ask a question'}">${esc(s.draft ?? '')}</textarea>
      <button class="cl-add" aria-label="Add context">${icon('plus')}</button>
      <button class="cl-send" aria-label="Send">${icon('up')}</button>
    </div>
    <div class="cl-tools">
      <button aria-label="Folder not found">${icon('warning', 16)}<span>Folder not found</span>${icon('down')}</button>
      <button aria-label="Local">${icon('local', 16)}<span>Local</span>${icon('down')}</button>
      <button class="cl-model"><span>${esc(s.model ?? 'Opus 5.6')}</span><span>High</span>${icon('down')}</button>
    </div>
  </div>`;
  return `<div class="claude app${s.narrow ? ' cl-narrow' : ''}">
    ${s.narrow ? '' : sidebar()}
    <main class="cl-main">
      <div class="cl-top">${s.narrow ? navigation : ''}<span>${chat ? esc(s.title || 'Session') : 'New session'}</span>
        <button class="cl-flip" aria-label="Toggle right panel">${icon('panel')}</button>
      </div>
      ${chat ? `<div class="cl-thread" data-scroll><div>${messages.map(message).join('')}</div></div>${composer}`
             : `<div class="cl-welcome">${greeting}${composer}</div>`}
    </main>
  </div>`;
}
