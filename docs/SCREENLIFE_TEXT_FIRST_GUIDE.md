# AI 穿越 / Screenlife 类视频「文字优先」叙事规范（Text-First Authoring Guide）

> **核心原则：AI 穿越类视频的灵魂是「文字本身 × 原生屏幕界面」，不是 AI 插画连环画。**
> 观众看 AI 穿越桌面电影，沉迷的是**打字的停顿与犹豫回删、搜狗拼音跳出的词条、QQ 正在输入后突然断联、AI 静默切换模型、冷冰冰的表格账目与新闻刷新、黑屏上一行精准的时间跃迁文字**。滥用图片会瞬间打破屏幕真实感，把电影感拉低成廉价 AI 漫剧。

---

## 1. 图片使用红线（严格白名单）

在编写 `pack: screenlife`（特别是 2008 / 复古桌面 + 现代 AI 穿越类）剧本时，**只有以下两类刚需允许使用图片**：

1. **真实证物照片文件（`.png` / `.jpg`）**：例如聊天传来的现场照片、旧底片、药盒实拍等，且应当自然地放在 `viewer_open`（Windows 图片和传真查看器）中克制使用（单章建议 ≤ 1–2 张）。
2. **监控 / 录像画面**：走廊监控、路口监控等，通过 `player_open`（暴风影音监控流）或 `browser_open.traffic_cam`（市政路况网页）呈现。

**除此之外，一律不要用图片！以下 4 类反模式严禁出现：**

- ❌ **禁止用 `cutaway` 插入全屏电影感 AI 插画**（如雨夜小巷、反派特写、特警破门、人物拥抱等）。高潮与转场完全应由文字本身完成（见第 2 节）。
- ❌ **禁止用 Python/PIL 把文字内容画成静态 PNG**（如把手机 QQ 聊天、冷链账本表格、贴吧嘲讽快照、火车票、档案清单画成 `.png` 再丢进 `cutaway` 或 `viewer_open`）。
- ❌ **禁止频繁用 `image_generate` 把 AI 分析变成出图 PPT**（单章最多 ≤ 1 次，且仅限真正需要“超分还原证物图”的剧情刚需；常规推演必须用思考链 + Markdown 表格 + 代码输出 + 结构化文字）。
- ❌ **禁止靠图片解释情绪**：用 `hesitate_delete`（打了又删）、`typing_before_sec`（对方正在输入却突然离线）、`set_ai_model`（顶部模型静默切换）、`text_card`（黑屏留白文字）表达情绪，比任何插画都更有后劲。

---

## 2. 图片反模式 → 纯文字原生原语速查表

| 你原本想画/生成的图 | ❌ 旧写法（过度用图） | ✅ 新写法（纯文字原生原语） |
| :--- | :--- | :--- |
| 开场氛围图 / 时间跃迁图 / 结局拥抱图 | `cutaway` + AI 电影插画 PNG | **`text_card`**（支持 `time_jump: { from, to }`、`theme: dark\|paper\|terminal\|crimson`、`typewriter`、`silence: true`） |
| 手机 QQ 警报 / 诺基亚求救短信截图 | PIL 画 `phone_*.png` 塞 `cutaway` | **`phone_chat`**（原生 `mobile_qq_2008` / `nokia_sms` / `sms_dark`，自动逐条弹出消息 + 提示音 + 断联系统提示） |
| 暗账表 / 失踪时间轴 / 通话记录表 | PIL 画 `doc_ledger_*.png` 塞 `viewer_open` | **`table_open`**（原生 2008 Excel 表格窗，支持 `highlight_rows` / `alert_rows` 标红 / `reveal_rows` 逐行显现 / `footer_note`） |
| 贴吧已删帖快照 / 凶手嘲讽帖 | PIL 画 `doc_taunt_*.png` 塞 `viewer_open` | **`browser_open`**（用 `alert_banner` 顶栏红框 + `replies` 结构化楼层 + `reveal_replies: true` 逐楼刷新 + `highlight_headlines`） |
| 关键手记 / 案卷摘录 / 线索标红 | 静态截图 PNG | **`notepad_open`**（支持 `typewriter: true` 逐行显现、`highlight_lines` 黄底、`alert_lines` 红框标红、`cursor_line`） |
| AI 复杂对比结论 / 时间窗推演 | 额外画信息图或调用 `image_generate` | **AI 回复内直接写 Markdown 表格**（`\| 时间 \| 事件 \| 结论 \|`）与引用块（`> ...`），Web UI 与 Rust 引擎原生双渲染 |
| 危机爆发 / 凶手威胁 / 破门瞬间 | `cutaway` 插反派持械图 / 特警破门图 | **`qq_message`（`typing_before_sec` + 说到一半连接中断）+ `terminal_alert`（实时行动回执）+ `browser_open`（次日突发新闻）+ `text_card`（黑屏时间落版）** |

---

## 3. 纯文字高张力写法示例

### ① 时间跃迁与章节留白（`text_card`）
```yaml
- action: text_card
  kicker: "时间锚点校验失败 · CLOCK ROLLBACK"
  time_jump:
    from: "2026-11-15 23:48"
    to: "2008-11-12 21:10"
  headline: "距离林可发来最后一条消息，还有 72 小时。"
  subline: "这一次，电脑右下角的日期停在了 2008 年。"
  theme: dark
  typewriter: true
  duration: 5.0
```

### ② 原生表格账本逐行标红（`table_open`）
```yaml
- action: table_open
  title: "宏康冷链夜间用电与失联交叉表.xls - Microsoft Excel"
  sheet_name: "异常用电审计"
  columns: ["日期", "登记名目", "异常去向/用电", "交叉比对"]
  rows:
    - ["2008-10-19", "药品保温测试", "旧冷库3号间 +412kWh", "市三中高二女生失联"]
    - ["2008-11-11", "批号 HK-0811-B7", "三所中学周边投放", "高三学姐周琳失踪"]
    - ["2008-11-15", "【加急清仓转运】", "19:30 3号冷间发车", "高危窗口：全员转移"]
  highlight_rows: [1]
  alert_rows: [2]
  reveal_rows: true
  footer_note: "审计结论：明面账目与失踪日期完全咬合，锁定北郊工业一路 18 号 3 号冷间。"
  duration: 6.5
```

### ③ 原生 2008 手机 QQ / 短信屏（`phone_chat`）
```yaml
- action: phone_chat
  style: mobile_qq_2008
  carrier: "中国移动 · EDGE"
  time: "02:18"
  contact: "Gemini (88402026)"
  status_line: "K407 次列车 · 信号 2 格"
  reveal_messages: true
  messages:
    - sender: "Gemini"
      time: "02:15:09"
      alert: true
      text: "【自主研判】02:14 门口拍到2名陌生男性撬门。你提及妹妹14次全叫「可宝」，来人首句直呼「林可」。"
    - sender: "Gemini"
      time: "02:16:40"
      text: "已静默切至 氦·中，编造城东旧邮局假情报将人调离。"
    - sender: "林屿"
      time: "02:18:11"
      is_self: true
      text: "干得漂亮，盯死冷库，我天亮到站。"
  caption: "02:18 · 疾驰回江城的 K407 夜车上，老手机屏幕亮了起来"
  duration: 7.5
```

### ④ 对方「正在输入…」后突然断联（`qq_message` + `typing_before_sec`）
```yaml
- action: qq_message
  contact: "可宝(39482107)"
  sender: "可宝"
  time: "19:22:48"
  typing_before_sec: 1.8
  text: "哥，他们把卷帘门拉下来了，墙上写着 COLD-03——"
  system_notice: "19:23:01 对方连接突然中断！"
  duration: 4.5
```

---

## 4. 自动校验护栏（`chl validate`）

运行 `chl validate script.yaml`（或 `--json`）时，引擎会自动执行 Screenlife 文字优先静态体检，并输出以下告警：
- `SCREENLIFE_IMAGE_CUTAWAY`：检测到全屏静态图 `cutaway`（提示改用 `text_card` 或 `phone_chat`）；
- `SCREENLIFE_TEXT_AS_PNG`：检测到把聊天/表格/贴吧/车票/档案画成 PNG 传入 `viewer_open` 或 `cutaway`（提示对应的原生文字原语）；
- `SCREENLIFE_IMAGE_GENERATE_OVERUSE`：单章多次调用 AI 出图卡片；
- `SCREENLIFE_HIGH_IMAGE_RATIO`：非监控类图片步骤占全片可见步骤比例过高（`> 20%` 且 `> 3` 步）。

> 注：`player_open`（监控画面）、`browser_open.traffic_cam`（路况监控）与少量真实证物照片文件（`viewer_open`）均在白名单内，不会误报。
