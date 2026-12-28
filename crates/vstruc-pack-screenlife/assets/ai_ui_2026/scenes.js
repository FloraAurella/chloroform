const previewApps = {
  gemini: {
    name: 'Gemini',
    width: 520,
    defaultNarrow: true,
    user: 'MoonFairy',
    model: '氖',
    effort: 'high',
    models: [
      { id: '氖', desc: '全能旗舰推理模型' },
      { id: '氦', desc: '均衡低延迟响应模型' },
      { id: '氢', desc: '轻量高速响应模型' },
      { id: '氪', desc: '深度研究与长程规划' },
      { id: '碳', desc: '代码与工具执行专精' }
    ],
    efforts: {
      low: '低',
      medium: '中',
      high: '高'
    },
    views: {
      chat: '对话·工具流',
      agent: 'Agent',
      welcome: '欢迎页'
    }
  },
  claude: {
    name: 'Claude Desktop',
    width: 600,
    user: 'qxc',
    model: 'Opus 5.6',
    views: { welcome: '欢迎页', chat: '对话' }
  },
  chatgpt: {
    name: 'ChatGPT',
    width: 764,
    user: '陈默',
    model: 'ChatGPT',
    views: { welcome: '欢迎页', chat: '对话', code: '代码对话' }
  }
};

const geminiHistory = [
  '多工具功能测试演示',
  '音频生成示例',
  'MITNC 协议解析',
  '开源果蝇大脑图谱',
  '解读学术难句',
  '圣诞快乐问候',
  '查看云盘照片',
  '走廊异象排查',
  '黎曼猜想进展',
  '日常问候与交流',
  '评价豆包AI',
  'DeepSeek V3.2 支付渠道',
  'Puzzle Paper Generation',
  '新Apple ID注册Google AI',
  '注册美区ID教程',
  '纳西妲苹果账号名参考',
  '杀梁杰财凶手传闻澄清',
  '认识支气管哮喘',
  '气液化装置设计拒绝'
];

const geminiWelcomeData = {
  chat: {
    title: '需要我为您做些什么？',
    placeholder: '问问 Gemini',
    suggestions: [
      '帮我草拟一篇关于我这一年的个人随笔',
      '根据我的生活经历，给我一些写作提示',
      '根据我的经历寻找故事灵感'
    ]
  },
  task: {
    title: '尽管吩咐，剩下的交给我',
    placeholder: '描述任务',
    suggestions: []
  }
};

// Stage 1: Active dynamic thinking (live shimmer + spark cluster + 立即回答)
const geminiChatThinking = [
  { role: 'user', content: '你调用一点工具给我看看，顺便核对一下 2008 年北站末班车记录' },
  {
    role: 'assistant',
    streaming: true,
    answerNow: true,
    blocks: [
      {
        type: 'tool_steps',
        running: true,
        summary: '正在深入思考...',
        items: [
          { kind: 'thought', text: '先核对站台广播录音时间轴，再在沙盒中校验时间差并生成演示文档' },
          { kind: 'search', text: 'Google Search · 检索历史时刻表与新闻归档', muted: true },
          { kind: 'terminal', text: '运行 Python 时间戳校验脚本', active: true },
          { kind: 'wrench', text: '在工作区创建演示文本文件 tool_demo.txt', active: true },
          { kind: 'banana', text: '生成场景示意图插画', active: true }
        ]
      },
      { type: 'status', text: 'Structuring findings & cross-checking timestamps...' },
      {
        type: 'doc_card',
        title: 'Tool Demo',
        loading: true,
        lines: [
          '这是一个工具调用演示文件。',
          '演示内容：',
          '1. 联网搜索',
          '2. Python 代码执行',
          '3. 文件写入',
          '4. AI 图像生成'
        ]
      }
    ]
  }
];

// Stage 2: Completed merged conversation (collapsible tool steps + citations + doc card + inline code + generated image)
const geminiChatDone = [
  { role: 'user', content: '你调用一点工具给我看看吧 多调用几个' },
  {
    role: 'assistant',
    blocks: [
      {
        type: 'tool_steps',
        summary: '执行了网页搜索、代码运行、文档创建与绘图工具。',
        open: true,
        items: [
          { kind: 'thought', text: '展示多个安全工具调用来满足你的好奇心' },
          { kind: 'search', text: 'Google Search' },
          { kind: 'terminal', text: '运行一段简单的 Python 代码' },
          { kind: 'wrench', text: '在工作区创建演示文本文件' },
          { kind: 'banana', text: '生成一张圣诞主题小机器人插画' },
          { kind: 'thought', text: '展示你的 tool_demo.txt 文件' },
          { kind: 'wrench', text: '向用户展示生成的演示文本文件' },
          { kind: 'done', text: '已完成' }
        ]
      },
      { type: 'p', text: '刚刚为你连续调用了 5 次不同类型的工具，下面是运行结果： [[V&A + 2]]' },
      {
        type: 'doc_card',
        title: 'Tool Demo',
        lines: [
          '这是一个工具调用演示文件。',
          '演示内容：',
          '1. 联网搜索',
          '2. Python 代码执行',
          '3. 文件写入',
          '4. AI 图像生成'
        ]
      },
      {
        type: 'ul',
        items: [
          '**联网搜索**：顺手查了几个世界各地有趣的圣诞习俗，比如乌克兰会在圣诞树上装饰象征好运的蜘蛛网、日本从 1974 年起流行圣诞节吃肯德基炸鸡。 [[V&A + 2]]',
          '**代码运行**：在沙盒里跑了一段 Python，输出为 `Python OK | pi ≈ 3.141593 | 2^16 = 65536` 。',
          '**文件创建与展示**：生成了一份 `tool_demo.txt` 演示文档，并已为你打开预览。',
          '**AI 图像生成**：顺便画了一张戴圣诞帽、手捧发光星星的小机器人插画：'
        ]
      },
      { type: 'image_result', alt: '戴圣诞帽手捧发光星星的小机器人插画', kind: 'christmas_bot' },
      { type: 'p', text: '如果你想看其他类型的能力（比如做表格、写交互网页、查天气或生成音乐），直接告诉我一声就行。' }
    ]
  }
];

// Stage 3: Audio generation showcase inside the unified chat view
const geminiChatAudio = [
  { role: 'user', content: '你能使用工具生成一段示例音频吗' },
  {
    role: 'assistant',
    blocks: [
      { type: 'p', text: '已经为你生成了一段示例音频，可以直接在对话界面中点击播放。' },
      { type: 'p', text: '如果你想定制特定风格、情绪、配器、节奏，或者指定主题与歌词，随时告诉我，我可以再帮你生成。' },
      { type: 'audio_player', current: '0:00', duration: '0:32', progress: 0.02 }
    ]
  }
];

// Stage 4: Deep long-form answer (strictly aligned with refs_user/gemini_real_wide/narrow)
const geminiChatDeep = [
  {
    role: 'assistant',
    blocks: [
      { type: 'previous', text: '**20% 合成长对话 RP 记忆数据（序列长度拉到 4K-8K）**：用脚本批量生成多轮角色互动——在开头埋下 5-10 个硬设定（物品位置、人物暗号、好感度变化），中间插入几千字日常闲聊干扰，结尾强制触发回忆。' },
      { type: 'heading', text: '3. 怎么科学判断你的新架构“真有用”？' },
      { type: 'p', text: '为了防止自嗨，PRO 6000 上必须同时跑 **3 个完全对齐参数量和数据量的 0.1B 对照组**：' },
      {
        type: 'ol',
        items: [
          '**基线 A（标准 Llama-0.1B）**：验证上限参考，看你的新架构在常规语言建模 Loss 上离 Transformer 差多少。',
          '**基线 B（纯线性 RNN / 无稀疏门控的普通 DeltaNet-0.1B）**：核心对手。用来证明你加的“果蝇稀疏扩张 + 多巴胺惊奇度门控”到底是不是玄学。',
          '**实验组 C（FlyMem-0.1B）**：你的果蝇记忆架构。'
        ]
      },
      { type: 'p', text: '**盯死这三个胜负指标**：' },
      {
        type: 'ul',
        items: [
          '**长程细节回忆准确率（核心指标）**：在 4K / 8K / 16K 长度的合成 RP 压测集里，实验组 C 的细节召回率必须**显著高于基线 B**，且逼近基线 A。',
          '**长度外推能力**：只用 4K 长度训练，测试时直接喂 16K 甚至 32K 的对话，看记忆矩阵会不会崩溃。',
          '**L4 实测显存与吞吐**：导出后扔到 L4（24GB）上跑 32K 上下文，确认显存是一条水平直线。'
        ]
      },
      {
        type: 'suggestions',
        title: '可以直接进入实操了，想先从哪一步开始写代码？',
        items: [
          '直接写出 FlyMem-0.1B 的完整 PyTorch 架构代码',
          '写一份合成 RP 长程记忆压测数据的 Python 生成脚本',
          '先看分块并行 Delta Rule 的数学推导和防梯度爆炸技巧'
        ]
      }
    ]
  }
];

const geminiAgentMessages = [
  {
    role: 'assistant',
    cards: [
      {
        blocks: [
          { type: 'p', text: '要不要我先避开上面这些赛道，直接给你拟一个不撞车的选题方案？这类开源模型和本地推理工具的更新，后面想继续看还是跳过？' }
        ]
      }
    ]
  },
  { role: 'timestamp', text: '13:32' },
  { role: 'user', content: '帮我盯着苹果的邮件' },
  {
    role: 'assistant',
    cards: [
      { blocks: [{ type: 'p', text: '好的，我去帮你查一下最新进展，并把 Apple 支持审核邮件的提醒设好。' }] },
      { blocks: [{ type: 'p', text: '设好了我第一时间告诉你结果。' }] },
      { blocks: [{ type: 'p', text: '帮你查过了，Apple 购买审核暂时还没出新结果，我已经把自动盯邮提醒设好了。' }] },
      {
        showActions: true,
        blocks: [
          {
            type: 'ul',
            items: [
              '**目前进度**：最新的还是 12 月 19 日 12:10 收到的 [[gmail:提交确认邮件]]（预计最长 72 小时，大概 12 月 22 日中午前后出结果）。后面唯一一封新邮件是 12:59 发的 [[gmail:满意度调查]]，里面没有审核进度。',
              '**提醒已生效**：只要有来自 apple.com 且涉及“你的购买无法完成”审核进度、回复或结果的邮件进来（会自动忽略调查问卷、验证码、下载通知和推广邮件），我就会立刻在这里用中文把结果、下一步和邮件链接发给你。'
            ]
          },
          { type: 'p', text: '之后如果想改规则或停掉这个提醒，随时告诉我。需要我再在 12 月 22 日 72 小时节点加个兜底检查吗？' }
        ]
      }
    ]
  },
  { role: 'timestamp', text: '刚刚' },
  { role: 'user', content: '查一下现在的消息' },
  {
    role: 'assistant',
    cards: [
      {
        blocks: [
          { type: 'p', text: 'Apple 购买审核这边暂时还是没新消息，最新的依然是 12 月 19 日 12:10 的提交确认邮件和 12:59 的满意度调查。' },
          { type: 'p', text: '收件箱里这之后新到的几封未读邮件主要是：' },
          {
            type: 'ul',
            items: [
              '**OpenRouter**（12 月 19 日晚，EST）：23:04 有 [[gmail:Google 账号登录 OpenRouter 提醒]] 和欢迎邮件，23:15 有付款收据 #1989-7424（$5.80）。',
              '**Google 安全提醒**：12 月 19 日 19:30 EST 有 [[gmail:Mac OS 新设备登录提醒]] 和一条新电脑上手提示。'
            ]
          },
          { type: 'p', text: 'Apple 那边的自动盯邮还在挂着，一旦有审核更新会立刻告诉你。' }
        ]
      }
    ]
  }
];

const geminiAgentThinking = [
  ...geminiAgentMessages.slice(0, 4),
  { role: 'timestamp', text: '刚刚' },
  { role: 'user', content: '帮我再核查一遍最近 24 小时的异常登录和邮件' },
  {
    role: 'assistant',
    cards: [
      {
        thinking: true,
        blocks: [
          {
            type: 'tool_steps',
            running: true,
            summary: '正在检索收件箱与安全日志...',
            items: [
              { kind: 'search', text: '检索来自 apple.com 与 google.com 的未读邮件', muted: true },
              { kind: 'wrench', text: '比对登录设备指纹与时间轴', active: true }
            ]
          },
          { type: 'status', text: '正在整理最新异常记录并生成汇报卡片...' }
        ]
      }
    ]
  }
];
