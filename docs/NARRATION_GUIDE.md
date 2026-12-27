# AI Agent 旁白与画面叙事规范（Visual-First Narration Guide）

> **核心铁律：画面已经呈现的内容，旁白绝不复述、绝不概括情节！**
> `Chloroform（氯仿）` 制作的是**沉浸式影像**（模拟恐怖、规则怪谈、复古电视、伪纪录片），不是“营销号电影解说”。任何把画面内容用第三人称总结一遍的旁白，都会瞬间破坏恐怖感、拖慢节奏并造成音画割裂。

---

## 1. 严禁出现的旁白反模式（Hard Anti-Patterns）

以下写法在 `tape.yaml` 的 `narration:` 中**一律禁止**：

1. **禁止“上帝视角剧情概括 / 剧透解说”**
   - ❌ 坏例子（复述画面 + 剧透）：“青槐苑三栋业主群，四十七人。物业张经理发出紧急守则……话音未落，群聊人数突然跳成了四十八，屏幕发红。”
   - ❌ 坏例子（替观众解释动作）：“你放下了手机，鬼使神差地走到窗边，缓缓拉开了窗帘。暴雨倾盆，路灯正在转为血红色。”
   - ❌ 坏例子（提前剧透突变）：“下一秒，它猛地把头仰到了极限，死死盯住了你的眼睛。”
   - **为什么错？** 观众自己有眼睛——微信气泡、人数 `(47) -> (48)`、窗帘拉开、路灯变红、人影仰头全在画面里！旁白抢着讲完，画面反而成了多余的 PPT，且强行把 4 秒的镜头拖成 15 秒的说书。

2. **禁止“每镜必配旁白”**
   - 沉默、留白、纯环境音与拟音（雨声、微信提示音、心跳、脚步声、敲门声、电流嗡鸣）本身就是最高级的叙事语言。
   - 规则怪谈 / 伪纪录片 / 黑底简笔画类型中，**全片至少 40%–70% 的镜头应当省略 `narration:`（纯画面 + 拟音/音乐）**。

3. **禁止旁白与字幕写两套完全不同的长文章**
   - 观众大脑无法同时高速阅读屏幕上的大段聊天记录/规则文字，又去听另一段长篇大论的解说。

---

## 2. 旁白必须“跟着画面内容走”的 3 种合法定位

只有在以下 **3 种画内真实声源（Diegetic）或极简契合场景** 下，才填写 `narration:`：

### 定位 A：画内真实播音 / 广播 / 广告声（Diegetic Broadcast）
- **适用场景**：`tv_broadcast`（电视台主持人、90 年代地方台商业广告、晚间新闻播报）、`eas_alert`（紧急广播）、`cable_schedule`（深夜电台/点播导视）。
- **写法**：旁白**就是画面里电视机正在播放的原声**，用播音腔/广告腔直接说画内台词，绝不跳出画面评价剧情。
- ✅ 好例子（`tv_broadcast` 广告画面）：
  - `narration: "欢迎收看回县好滋味！老街肉丸汤，每天凌晨两点准时开灶。"`
- ✅ 好例子（`tv_broadcast` 插播新闻）：
  - `narration: "本台插播紧急通知：老菜场旧址已于一九九五年拆除，请勿轻信凌晨广告。"`

### 定位 B：严格逐字朗读屏幕文字 / 规则（Verbatim Rule Reading）
- **适用场景**：`rule_slide`、`waveform_card`、`os_dialog`、`hijack`。
- **写法**：**画面上打出什么字，语音就念什么字**（或仅念最核心的一条规则），绝不额外加“然而就在这时”“你惊恐地发现”等画外解说词。
- ✅ 好例子（画面显示 `规则 18：不要尝试离开`）：
  - `narration: "规则十八，不要尝试离开。"`
- ✅ 好例子（画面突发红字篡改 `拉开窗帘`）：
  - `narration: "拉开窗帘。"`（配合 `pitch_scale: 0.72` + `stutter_end: 2`）

### 定位 C：极短的第一人称/画内低语或语音消息（Terse In-World Whisper）
- **适用场景**：仅在关键情绪转折点（如看到窗外人影、手机弹出最后一条消息、黑屏收尾），作为**画内语音消息**或**1 句极短低语（≤ 12–15 字）**，补充画面没直接说出的声音线索。
- ✅ 好例子（微信弹出一条语音消息，画面只显示语音条）：
  - `narration: "别往楼下看……它听得见。"`（带 `broadcast_filter: true`）
- ✅ 好例子（`ending_credits` 画面只有红字 `你，刚才拉开窗帘了吗？`）：
  - 省略 `narration:`（用 `bell_toll` 钟声留白），或只念画面原句 `"你，刚才拉开窗帘了吗？"`。

---

## 3. 分场景旁白决策对照表（Scene Narration Matrix）

Agent 编写 `tape.yaml` 时，按镜头类型严格对照执行：

| 镜头类型 / 画面内容 | 是否需要 `narration` | 推荐声音设计（让画面自己说话） |
| :--- | :---: | :--- |
| **微信聊天 / 短信 / 手机锁屏**（`image_card`） | **默认不加（省略）** | 仅用 `tone` 合成微信提示音 + `noir_rain` + `clock_tick`；给足 `duration_sec: 4.5–6.5` 让观众自己读完聊天气泡！仅在模拟“微信语音消息”时加 ≤ 12 字画内语音 |
| **推窗看户外 3D / 实景画面**（`scene3d` / `video_card` / `image_card`） | **默认不加（省略）** | 全靠 `noir_rain`、`whistle_wind`、`distant_siren`、`heartbeat`、`horror_riser` 营造压迫感；突变瞬间用 `sub_bass_hit` + `tape_screech` |
| **CCTV 监控录像**（`cctv_feed` / `scene3d`+`camera_label`） | **默认不加（省略）** | 纯监控底噪 + `footsteps` 脚步声 + `radio_tuning` 信号干扰；绝不解说“监控里走进来一个人” |
| **手绘简笔画 / 纸条卡片**（`sketch_card` / `chapter_card`） | **可选极简（≤ 12 字）** | 优先省略（靠 `chalk_write` + `music_box`），若配音则**只念底部字幕原句** |
| **规则页 / 弹窗 / 劫持**（`rule_slide` / `os_dialog` / `hijack`） | **逐字朗读原文** | 只念屏幕上的规则或警告文字本身，不加剧情总结 |
| **复古电视节目 / 新闻 / 广告**（`tv_broadcast` / `cable_schedule`） | **画内播音台词** | 模拟主持人/广告员/播音员口吻直接播报，配合 `news_stinger` / `commercial_chime` + `broadcast_filter: true` |
| **4 帧闪现 / 死寂黑屏**（`subliminal` / `dead_air`） | **默认不加** | `subliminal` 用 `static_burst`；`dead_air` 保持绝对死寂或仅单点拟音（`door_knock` / `water_drip` / `tv_sign_off`） |

---

## 4. 实战对比（Before vs After）

### ❌ 反例：旁白概括情节（严禁！）
```yaml
- id: outdoor_3d_reveal
  type: scene3d
  preset: rainy_courtyard
  duration_sec: 5.5
  caption: "你还是没忍住，轻轻拉开了窗帘一角，望向雨夜中的小区中庭……"
  narration: "你放下了手机，鬼使神差地走到窗边，缓缓拉开了窗帘。暴雨倾盆，中庭那盏老路灯正在诡异地转为血红色。"
```
*问题*：把 5.5 秒的 3D 推窗镜头硬生生拖成 13 秒的念经；而且“拉窗帘、暴雨、路灯变红”画面已经演得清清楚楚！

### ✅ 正例：画面驱动 + 纯声音叙事（推荐！）
```yaml
- id: outdoor_3d_reveal
  type: scene3d
  preset: rainy_courtyard
  duration_sec: 6.0
  # 省略 narration！让观众沉浸在推开窗帘、暴雨和红灯逼近的压迫感中
  caption: "02:17 · 窗外"
  sub_bass_hit: true
  audio:
    - offset_sec: 0.1
      gain: 0.42
      source: { kind: synth, preset: whistle_wind, duration_sec: 5.6 }
      fx: { reverb: 0.35 }
    - offset_sec: 2.0
      gain: 0.32
      source: { kind: synth, preset: distant_siren, duration_sec: 3.4 }
      fx: { pan: -0.45, reverb: 0.50 }
```

### ✅ 正例：画面内文字/播音同步（仅念画面内容）
```yaml
- id: real_rules
  type: rule_slide
  rule_number: "守则 02"
  body: "三栋只有 47 户。如果群人数变成 48，立刻锁门。"
  typewriter: true
  # 旁白只读屏幕上的规则原句，不添加任何“你这时才意识到”之类的解说
  narration: "守则二。三栋只有四十七户。如果群人数变成四十八，立刻锁门。"
```

---

## 5. Agent 提交剧本前的 4 项自检清单

在执行 `chl render` 前，逐镜核对：
1. **删减测试**：把当前镜头的 `narration` 删掉，观众看画面+字幕能看懂吗？如果**能看懂**，且它不是电视播音员/规则原文，就**直接删掉 `narration`**！
2. **禁词扫描**：检查 `narration` 是否包含“你看到 / 你发现 / 话音未落 / 下一秒 / 原来 / 然而 / 突然弹出 / 鬼使神差”等解说腔词汇——**有则必删**。
3. **留白比例**：统计全片有 `narration` 的镜头占比。微信/监控/户外/极简怪谈类应保持 **≥ 50% 镜头无旁白**，靠程序化拟音和停顿制造紧张感。
4. **时长匹配**：无旁白镜头按观众阅读屏幕文字的自然速度设置 `duration_sec`（聊天气泡 4.5–6.5s，纯氛围 3D/监控 4.5–6.0s，强冲击突变 3.5–4.5s）。
