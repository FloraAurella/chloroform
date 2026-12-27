// Classic script; the preview shell supplies esc, rich and codeBlock.
function chatgpt(s = {}) {
  const view = s.view || 'welcome';
  const welcome = view === 'welcome';
  const code = view === 'code';
  const member = s.account ? s.account === 'member' : code;
  const en = member && view === 'chat';
  const user = s.user || '陈默';
  const draft = s.draft || '';
  const label = (zh, english) => en ? english : zh;

  const paths = {
    menu: '<path d="M4 8h16M4 16h10" stroke-width="2"/>',
    sidebar: '<rect x="3" y="4" width="18" height="16" rx="4"/><path d="M10 4v16"/>',
    new: '<path d="M12 4H7a4 4 0 0 0-4 4v9a4 4 0 0 0 4 4h9a4 4 0 0 0 4-4v-5M17.3 3.6a2.2 2.2 0 0 1 3.1 3.1l-8.6 8.6-4 1 1-4z"/>',
    search: '<circle cx="10.5" cy="10.5" r="7.5"/><path d="m16 16 5 5"/>',
    library: '<rect x="2.7" y="8.6" width="13.6" height="12.6" rx="3.5" transform="rotate(-9 9.5 15)"/><path d="M8.4 7.9 9 5.3a3.3 3.3 0 0 1 3.9-2.7l6 1a3.3 3.3 0 0 1 2.7 3.8l-1.1 6a3.3 3.3 0 0 1-3.4 2.8M3.4 17l3.1-3.5a1.6 1.6 0 0 1 2.3-.3l6.2 5.1"/><circle cx="12.2" cy="11.9" r="1" fill="currentColor" stroke="none"/>',
    bag: '<path d="M5 7.5h14l1.4 11a2.2 2.2 0 0 1-2.2 2.5H5.8a2.2 2.2 0 0 1-2.2-2.5zM9 9V5.8a3 3 0 0 1 6 0V9"/>',
    research: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c-5.5 5-5.5 13 0 18 5.5-5 5.5-13 0-18Z"/>',
    orbit: '<circle cx="12" cy="12" r="9"/><path d="M4 16c4 0 7.5-3 7.5-7.5V6M20 8c-4 0-7.5 3-7.5 7.5V18"/>',
    apps: '<rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="7" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/><rect x="13.5" y="13.5" width="7" height="7" rx="2"/>',
    pro: '<path d="M10.5 3a3 3 0 0 1 3 0l5.3 3a3 3 0 0 1 1.5 2.6v6.8a3 3 0 0 1-1.5 2.6l-5.3 3a3 3 0 0 1-3 0l-5.3-3a3 3 0 0 1-1.5-2.6V8.6A3 3 0 0 1 5.2 6z"/><path d="M12 7.5c.6 3.3 1.2 3.9 4.5 4.5-3.3.6-3.9 1.2-4.5 4.5-.6-3.3-1.2-3.9-4.5-4.5 3.3-.6 3.9-1.2 4.5-4.5" fill="currentColor" stroke="none"/>',
    help: '<circle cx="12" cy="12" r="9"/><circle cx="12" cy="12" r="4"/><path d="m5.6 5.6 3.6 3.6m5.6 5.6 3.6 3.6m0-12.8-3.6 3.6m-5.6 5.6-3.6 3.6"/>',
    scope: '<path d="m3 11 12-5 2.1 5.6-12.4 4.2a1.6 1.6 0 0 1-2-1L2 13a1.5 1.5 0 0 1 1-2ZM15 6l-.5-1.5 3.8-1.4L22 13l-3.8 1.4-1.1-2.8M11 14l-3 7m4-7 4 7"/>',
    settings: '<path d="m9.5 3 .6-1h3.8l.6 2 2.6 1.5 2.1-.4 1.9 3.3-1.4 1.7v3.8l1.4 1.7-1.9 3.3-2.1-.4-2.6 1.5-.6 2h-3.8l-.6-2-2.6-1.5-2.1.4-1.9-3.3 1.4-1.7v-3.8L2.9 8.4l1.9-3.3 2.1.4L9.5 4Z"/><circle cx="12" cy="12" r="3.2"/>',
    plus: '<path d="M5 12h14M12 5v14" stroke-width="1.9"/>',
    mic: '<rect x="8" y="2" width="8" height="13" rx="4"/><path d="M4.5 13.5a8 8 0 0 0 15 0M12 19v3"/>',
    up: '<path d="M12 20V4m-7 7 7-7 7 7" stroke-width="2"/>',
    down: '<path d="M12 4v16m-7-7 7 7 7-7"/>',
    chevron: '<path d="m5 9 7 7 7-7"/>',
    share: '<path d="M12 15V3M7.5 7.5 12 3l4.5 4.5M4 13v4.5A2.5 2.5 0 0 0 6.5 20h11a2.5 2.5 0 0 0 2.5-2.5V13"/>',
    more: '<g fill="currentColor" stroke="none"><circle cx="12" cy="5" r="1.4"/><circle cx="12" cy="12" r="1.4"/><circle cx="12" cy="19" r="1.4"/></g>',
    tools: '<path d="M3 7h3m5 0h10M3 17h10m5 0h3"/><circle cx="8.5" cy="7" r="2.5"/><circle cx="15.5" cy="17" r="2.5"/>',
    voice: '<path d="M4 10v4M8 6v12m4-15v18m4-13v8m4-6v4" stroke-width="2.4"/>',
    copy: '<rect x="3" y="7" width="14" height="14" rx="3"/><path d="M7 7V6a3 3 0 0 1 3-3h8a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3h-1"/>',
    like: '<path d="M7 10v10H4a1 1 0 0 1-1-1v-8a1 1 0 0 1 1-1h3Zm0 0 4-7c3 0 3.5 2 2.5 6H19a2 2 0 0 1 2 2.5l-1.6 6.4A3 3 0 0 1 16.5 20H7"/>',
    pen: '<path d="m4 16-1 5 5-1L21 7l-4-4Zm10-10 4 4"/>',
    retry: '<path d="M4 10a8 8 0 0 1 13.6-3.6L20 9m0-5v5h-5m5 5a8 8 0 0 1-13.6 3.6L4 15m0 5v-5h5"/>'
  };
  // The six curved bands meet around an open hexagon.
  paths.logo = Array.from({length: 6}, (_, i) =>
    `<path transform="rotate(${60 * i} 12 12)" stroke-width="1.86" d="M12 15.53 5.9 12V6.6A5.42 5.42 0 0 1 16.1 3.98"/>`).join('');
  paths.dislike = `<g transform="rotate(180 12 12)">${paths.like}</g>`;
  const icon = (name, size = 20) => `<svg aria-hidden="true" width="${size}" height="${size}" viewBox="0 0 24 24" stroke="currentColor" fill="none" stroke-width="1.65" stroke-linecap="round" stroke-linejoin="round">${paths[name]}</svg>`;
  const actionAttr = action => action ? ` data-action="${action}"` : '';
  const button = (name, text, action, size, cls = '') => `<button type="button" class="gp-icon ${cls}" aria-label="${text}"${actionAttr(action)}>${icon(name, size)}</button>`;
  const sidebarToggle = button('sidebar', label('切换侧边栏', 'Toggle sidebar'), 'sidebar', 20, 'gp-toggle');
  const railItems = [
    ['new', '新聊天', 'welcome'], ['library', '库'], ['bag', '购物'], ['orbit', '探索'],
    ['pro', '升级套餐'], ['help', '帮助'], ['scope', '研究'], ['settings', '设置']
  ];
  const rail = `<aside class="gp-rail">${sidebarToggle}${railItems.map(([name, text, action]) => button(name, text, action, 19)).join('')}</aside>`;

  function sidebar() {
    const nav = en ? [['new', 'New chat', 'welcome'], ['search', 'Search chats'], ['library', 'Library'], ['apps', 'GPTs']]
      : [['new', '新聊天', 'welcome'], ['search', '搜索聊天'], ['library', '图像'], ['research', '深度研究']];
    const history = s.history ?? (en ? [
      'A roast based on our chats', 'What makes a story memorable?', 'Clean up a voice recording', 'Notes from the night train',
      'Writing a better opening line', 'Editing tips for short films', 'Check a timestamp in Python', 'Dialogue without exposition',
      'Storyboard for a rainy evening', 'Find missing frames in a clip', 'Designing a soundscape', 'Three ways to end a scene'
    ] : ['校验日志时间差脚本', '你都有哪些功能？', '2008 站台时刻表核对', '提取照片中的拍摄时间', '录音文件降噪方法', '整理采访逐字稿', '查找重复的日志记录']);
    const rows = history.map((text, i) => `${i === 0 || i === 10 ? `<div class="gp-period">${i === 0 ? label('今天', 'Today') : label('过去 30 天', 'Previous 30 Days')}</div>` : ''}<button type="button" data-action="chat" class="gp-history${!welcome && !i ? ' gp-selected' : ''}">${esc(text)}</button>`).join('');
    return `<aside class="gp-side">
      <div class="gp-mast">${button('logo', 'ChatGPT', 'welcome', 22)}${sidebarToggle}</div>
      <nav>${nav.map(([name, text, action]) => `<button type="button"${actionAttr(action)}>${icon(name, 18)}${text}</button>`).join('')}</nav>
      <div class="gp-recent">${rows}</div>
      <button type="button" class="gp-plan"><span>${icon('pro', 19)}</span><span>${label('升级套餐', 'Upgrade plan')}<small>${label('获取更多高级模型的使用权限', 'More access to the best models')}</small></span></button>
    </aside>`;
  }

  function header() {
    const menu = button('menu', label('打开侧边栏', 'Open sidebar'), 'sidebar', 26, 'gp-menu');
    if (!member) return `<header class="gp-top">${menu}<button type="button" class="gp-login">登录</button><button type="button" class="gp-signup">免费注册</button></header>`;
    const avatar = en && user === '陈默' ? `<svg viewBox="0 0 28 28" width="28" height="28" aria-hidden="true"><circle cx="14" cy="14" r="14" fill="#f1d3b7"/><path d="M7 23V10h3V5h3v3h4V6h4v5h3v3H13v3h4v4h-5v3H9v-4H6v-4H4v-5z" fill="#44814c"/><path d="M10 18h6v3h4v4h-3v-3h-5v3H9z" fill="#345875"/><circle cx="18" cy="10" r="1.3"/></svg>` : esc(Array.from(user)[0] || '');
    return `<header class="gp-top">${menu}<button type="button" class="gp-model"><span>${esc(s.model || 'ChatGPT')}</span>${icon('chevron', 15)}</button>
      <button type="button" class="gp-share" aria-label="${label('共享', 'Share')}">${icon('share', 16)}<span>${label('共享', 'Share')}</span></button>
      ${button('more', label('更多', 'More'))}<button type="button" class="gp-avatar" aria-label="${esc(user)}">${avatar}</button></header>`;
  }

  const guestReply = `我可以帮你做很多事情！简单来说，我既是一个聊天助手，也可以充当你的研究助手、写作助手、编程助手、学习老师和创意伙伴。

下面给你介绍一下我的主要功能。

### 🧠 1. 知识问答与分析
- 解答科学、历史、地理、经济等问题。
- 分析复杂问题，提供逻辑推理。
- 解释专业术语和难懂的概念。
- 比较不同观点，分析利弊。
- 翻译中文、英文及其他语言。

### 🌐 2. 联网搜索与信息查询
- 搜索最新新闻和国际事件。
- 查询企业、人物、产品和机构资料。
- 查询天气、汇率、体育赛事。
- 寻找附近餐厅、商店和服务。
- 查找网站、论文、报告及学习资料。

### ✍️ 3. 写作与办公
- 写邮件、报告、简历和商业计划。
- 修改文章，让表达更专业。
- 写演讲稿、宣传文案和社交媒体内容。
- 总结长篇文章和文件。
- 制作会议纪要和工作计划。

### 💻 4. 编程与技术
- 编写 Python、JavaScript 等代码。
- 定位报错并解释原因。
- 设计网站和自动化脚本。
- 分析数据并绘制图表。
- 讲解算法和数据库查询。

### 📚 5. 学习与辅导
- 制订学习计划。
- 逐步讲解数学题。
- 模拟面试、练习英语口语。
- 整理笔记和复习提纲。
- 根据你的进度设计练习题。

### 🎨 6. 图像与创意
- 分析照片和截图中的信息。
- 设计海报和插画方案。
- 按描述生成图片。
- 为短视频撰写脚本。
- 构思角色、场景和故事情节。

### 📊 7. 文件与数据分析
- 阅读和总结文档。
- 对比多个版本的文件。
- 清理和分析表格数据。
- 提取关键信息。
- 解释数据中的变化趋势。

### 🗓️ 8. 日常生活与规划
- 规划旅行路线和预算。
- 推荐书籍、电影和音乐。
- 根据现有食材设计食谱。
- 制订健身计划。
- 帮你比较不同的购物选择。

你可以直接告诉我你现在想解决的问题，我们一起试试看。`;
  const enReply = `You asked for it. You’re the kind of person who opens a blank document, types “Final Draft,” and immediately saves it as **Final Draft v2**. The plot hasn’t even started and the file already has a sequel.

You spent an entire evening figuring out whether a train left four minutes late. Meanwhile, your main character has been standing on the platform since Tuesday, waiting for you to finish naming the folders.

And the attention to detail? You asked for a natural pause in a conversation and then measured it to the nearest frame. Somewhere, a perfectly good silence is waiting for your approval.

But I respect the commitment. You could turn a grocery list into a three-act mystery, complete with a suspiciously timed receipt and a witness who remembers the weather a little too well.

The funniest part is that after all that meticulous detective work, you’re still going to ask for one more “quick” revision. 🔥 🤡`;
  const codeReply = [
    {type: 'p', text: '可以。假设两条记录来自同一天，用 Python 的 **datetime** 就能算出列车实际进站与广播之间的时间差。'},
    {type: 'code', language: 'python', text: `from datetime import datetime

fmt = "%H:%M:%S"
broadcast = datetime.strptime("21:14:06", fmt)
arrival = datetime.strptime("21:18:11", fmt)
seconds = int((arrival - broadcast).total_seconds())
minutes, seconds = divmod(seconds, 60)
print(f"时间差：{minutes} 分 {seconds:02d} 秒")`},
    {type: 'p', text: '### 核验结果\n- **时间差**：列车实际进站比广播晚了 **4 分 05 秒**。\n- **下一步**：核对两份日志的时区和设备校时记录，排除本地时钟偏移。'}
  ];
  const messages = s.messages ?? [
    {role: 'user', content: code ? '帮我写一段 Python 脚本校验昨晚站台广播和进站日志的时间差' : en ? 'Roast me based on our previous chats. Don’t hold back.' : '你都有哪些功能？'},
    code ? {role: 'assistant', blocks: codeReply} : {role: 'assistant', content: en ? enReply : guestReply}
  ];

  function markdown(text) {
    return text.trim().split(/\n\s*\n/).map(part => {
      const lines = part.split('\n');
      const heading = lines[0].match(/^#{1,4}\s+(.+)$/);
      const title = heading ? `<h3>${rich(heading[1])}</h3>` : '';
      if (heading) lines.shift();
      if (!lines.length) return title;
      const list = /^[-*] /.test(lines[0]) ? 'ul' : /^\d+\. /.test(lines[0]) ? 'ol' : '';
      return title + (list ? `<${list}>${lines.map(line => `<li>${rich(line.replace(/^(?:[-*]|\d+\.)\s+/, ''))}</li>`).join('')}</${list}>` : `<p>${lines.map(line => rich(line)).join('<br>')}</p>`);
    }).join('');
  }
  const controls = `<div class="gp-actions">${button('copy', label('复制', 'Copy'), null, 18)}${button('like', label('赞', 'Good response'), null, 18)}${button('dislike', label('踩', 'Bad response'), null, 18)}${button('pen', label('编辑', 'Edit'), null, 18)}<button type="button" aria-label="${label('重新生成', 'Try again')}">${icon('retry', 18)}${icon('chevron', 12)}</button></div>`;
  function renderMessage(message) {
    if (message.role === 'user') return `<div class="gp-bubble">${esc(message.content || '')}</div>`;
    const body = message.blocks ? message.blocks.map(block => {
      if (block.type === 'image_result' || block.type === 'audio_player' || block.type === 'web_search' || block.type === 'file_chip' || block.type === 'alert_banner') {
        return sharedCardBlock(block);
      }
      if (block.type === 'thinking') {
        return `<div class="v-card-chip"><span>💭 ${esc(block.title || '思考过程')}</span><small>${esc((block.text || '').slice(0, 48))}</small></div>`;
      }
      if (block.type === 'heading') return `<h3>${rich(block.text || '')}</h3>`;
      if (block.type === 'ul' || block.type === 'ol') {
        return `<${block.type}>${(block.items || []).map(it => `<li>${rich(it)}</li>`).join('')}</${block.type}>`;
      }
      const title = block.title ? `<h3>${rich(block.title)}</h3>` : '';
      return title + (block.type === 'code' ? codeBlock(block.language || 'text', block.text || '', block.outputLines) : markdown(block.text || ''));
    }).join('') : markdown(message.content || '');
    return `<article class="gp-answer">${body}${controls}</article>`;
  }

  function composer() {
    const input = `<textarea rows="1" data-draft aria-label="${label('询问 ChatGPT', 'Ask anything')}" placeholder="${label('询问 ChatGPT', 'Ask anything')}">${esc(draft)}</textarea>`;
    const add = button('plus', label('添加', 'Add'), null, member ? 21 : 24);
    const mic = button('mic', label('听写', 'Dictate'), null, member ? 19 : 22, 'gp-mic');
    const send = button(member && !draft ? 'voice' : 'up', member && !draft ? label('语音模式', 'Voice mode') : label('发送', 'Send'), 'chat', member && !draft ? 20 : 21, 'gp-send');
    return `<div class="gp-compose">${member ? `${input}<div class="gp-tools">${add}<button type="button">${icon('tools', 17)}${label('工具', 'Tools')}</button>${mic}${send}</div>` : `${add}${input}${mic}${send}`}</div>`;
  }
  const note = member ? label('ChatGPT 也可能会犯错。请核查重要信息。', 'ChatGPT can make mistakes. Check important info.') : 'ChatGPT 是 AI。使用即表示你同意我们的<u>条款</u>和<u>隐私政策</u>。聊天内容可能会被审核，并用于改进我们的 AI 模型。<u>了解更多</u>';
  const footer = `<footer>${note}</footer>`;
  const content = welcome ? `<div class="gp-center" data-scroll><div class="gp-column"><h1>${esc(s.welcomeTitle || '你想做点什么？')}</h1>${composer()}<button type="button" class="gp-suggestion" data-action="chat">你都有哪些功能？</button></div></div>${footer}`
    : `<div class="gp-scroll" data-scroll><div class="gp-column">${messages.map(renderMessage).join('')}</div></div>
      <div class="gp-dock"><div class="gp-column">${!member || s.messages ? button('down', label('滚动到底部', 'Scroll to bottom'), 'bottom', 20, 'gp-bottom') : ''}${composer()}</div>${member ? footer : ''}</div>`;
  return `<div class="gpt app" data-gp-account="${member ? 'member' : 'guest'}" data-gp-theme="${s.theme === 'light' ? 'light' : 'dark'}" data-gp-view="${welcome ? 'welcome' : code ? 'code' : 'chat'}" data-gp-narrow="${!!s.narrow}" lang="${en ? 'en' : 'zh-CN'}">
    ${member ? sidebar() : rail}<div class="gp-main">${header()}${content}</div>
  </div>`;
}
