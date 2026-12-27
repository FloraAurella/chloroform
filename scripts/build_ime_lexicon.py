#!/usr/bin/env python3
"""Build frequency-ranked Chinese character + word lexicon for vstruc-pack-screenlife.

Inputs (MIT-licensed upstream open-source datasets):
  - jieba_dict.txt   (https://github.com/fxsjy/jieba)
  - pinyin.txt       (https://github.com/mozillazg/pinyin-data)
  - large_pinyin.txt (https://github.com/mozillazg/phrase-pinyin-data)

Outputs into crates/vstruc-pack-screenlife/assets/ime/:
  - pinyin_dict.tsv  (char \t primary_py \t freq, sorted by freq desc)
  - words_dict.tsv   (word \t freq \t pos [\t polyphone_py], sorted by freq desc)
"""

from __future__ import annotations

import argparse
import os
import unicodedata
from collections import defaultdict

# Modern colloquial / AI / Screenlife supplement not present (or under-weighted) in 2012 jieba dict.
# Format: (word, freq, pos, optional_pinyin_override)
MODERN_SUPPLEMENT: list[tuple[str, int, str, str | None]] = [
    ("帮我", 18000, "v", None),
    ("查一下", 12000, "v", None),
    ("看一下", 14000, "v", None),
    ("搜一下", 9000, "v", None),
    ("找一下", 8500, "v", None),
    ("问一下", 8000, "v", None),
    ("改一下", 7500, "v", None),
    ("写一下", 6500, "v", None),
    ("算一下", 5500, "v", None),
    ("发给我", 9500, "v", None),
    ("发一下", 6000, "v", None),
    ("告诉我", 14000, "v", None),
    ("不知道", 24000, "v", None),
    ("没问题", 16000, "l", None),
    ("为什么", 18000, "r", None),
    ("怎么样", 16000, "r", None),
    ("怎么办", 14000, "r", None),
    ("是不是", 18000, "v", None),
    ("有没有", 17000, "v", None),
    ("能不能", 15000, "v", None),
    ("可不可以", 8000, "v", None),
    ("不好意思", 9000, "l", None),
    ("等等我", 3000, "v", None),
    ("别回头", 2500, "v", None),
    ("复原图", 1200, "n", None),
    ("效果图", 3200, "n", None),
    ("示意图", 2800, "n", None),
    ("平面图", 2400, "n", None),
    ("路线图", 2200, "n", None),
    ("架构图", 2600, "n", None),
    ("流程图", 3000, "n", None),
    ("监控录像", 2400, "n", None),
    ("监控画面", 2200, "n", None),
    ("时间线", 2800, "n", None),
    ("大模型", 6500, "n", None),
    ("智能体", 4200, "n", None),
    ("提示词", 4800, "n", None),
    ("分词器", 2400, "n", None),
    ("输入法", 5200, "n", None),
    ("搜狗输入法", 1800, "nz", None),
    ("工作流", 4500, "n", None),
    ("知识库", 3800, "n", None),
    ("向量库", 1800, "n", None),
    ("上下文", 5200, "n", None),
    ("工具调用", 2600, "vn", None),
    ("流式输出", 2200, "vn", None),
    ("流式响应", 2000, "vn", None),
    ("深度思考", 2800, "vn", None),
    ("代码审查", 2400, "vn", None),
    ("单元测试", 3600, "vn", None),
    ("渲染管线", 2200, "n", None),
    ("关键帧", 2600, "n", None),
    ("时间轴", 3000, "n", None),
    ("录屏", 3800, "vn", None),
    ("截图", 6800, "vn", None),
    ("截屏", 3200, "vn", None),
    ("窄屏", 1400, "n", None),
    ("宽屏", 2200, "n", None),
    ("横屏", 2400, "n", None),
    ("竖屏", 2600, "n", None),
    ("动效", 3400, "n", None),
    ("交互", 5800, "vn", None),
    ("前端", 6200, "n", None),
    ("后端", 5800, "n", None),
    ("全栈", 2800, "n", None),
    ("部署", 6400, "vn", None),
    ("打包", 5200, "v", None),
    ("排查", 4800, "v", None),
    ("复现", 4200, "v", None),
    ("定位", 5600, "vn", None),
    ("重构", 4600, "v", None),
    ("调优", 2600, "v", None),
    ("报错", 5200, "v", None),
    ("崩溃", 4400, "v", None),
    ("卡顿", 3400, "a", None),
    ("闪烁", 3200, "v", None),
    ("弹窗", 4600, "n", None),
    ("候选框", 1600, "n", None),
    ("输入框", 3800, "n", None),
    ("任务栏", 2800, "n", None),
    ("状态栏", 3200, "n", None),
    ("侧边栏", 3400, "n", None),
    ("浏览器", 6500, "n", None),
    ("服务器", 7200, "n", None),
    ("数据库", 7800, "n", None),
    ("缓存", 5600, "n", None),
    ("接口", 7400, "n", None),
    ("源码", 4800, "n", None),
    ("仓库", 5600, "n", None),
    ("分支", 4800, "n", None),
    ("提交", 6200, "v", None),
    ("合并", 5400, "v", None),
    ("推送", 4600, "v", None),
    ("拉取", 3400, "v", None),
    ("命令行", 3600, "n", None),
    ("终端", 5200, "n", None),
    ("脚本", 5800, "n", None),
    ("配置文件", 4600, "n", None),
    ("环境变量", 3800, "n", None),
    ("黎曼猜想", 1500, "nz", None),
    ("费马大定理", 1200, "nz", None),
    ("哥德巴赫猜想", 1200, "nz", None),
    ("量子计算", 2600, "n", None),
    ("人工智能", 9500, "n", None),
    ("机器学习", 6800, "n", None),
    ("深度学习", 6400, "n", None),
    ("神经网络", 5400, "n", None),
    ("自然语言", 4200, "n", None),
    ("词库", 2600, "n", None),
    ("词表", 2200, "n", None),
    ("字频", 1600, "n", None),
    ("词频", 2000, "n", None),
    ("多音字", 2400, "n", None),
    ("连贯性", 3200, "n", None),
    ("一句话", 8500, "n", None),
    ("这一版", 2400, "r", None),
    ("上一版", 2200, "r", None),
    ("下一版", 2200, "r", None),
    ("微信", 12000, "nz", None),
    ("朋友圈", 6500, "n", None),
    ("小红书", 5200, "nz", None),
    ("抖音", 6800, "nz", None),
    ("哔哩哔哩", 3200, "nz", None),
    ("知乎", 5400, "nz", None),
    ("淘宝", 7200, "nz", None),
    ("外卖", 6800, "n", None),
    ("快递", 7400, "n", None),
    ("高铁", 7600, "n", None),
    ("扫码", 4600, "v", None),
    ("二维码", 5200, "n", None),
    ("短视频", 5800, "n", None),
    ("直播间", 4600, "n", None),
    ("弹幕", 4200, "n", None),
    ("热搜", 4800, "n", None),
    ("网盘", 4200, "n", None),
    ("云盘", 3400, "n", None),
    ("高清", 6200, "a", None),
    ("超清", 3200, "a", None),
    ("像素", 4800, "n", None),
    ("分辨率", 4400, "n", None),
    ("帧率", 3200, "n", None),
    ("比特率", 1800, "n", None),
    ("音轨", 2200, "n", None),
    ("字幕", 5200, "n", None),
    ("配音", 4200, "vn", None),
    ("剪辑", 5400, "vn", None),
    ("转场", 3200, "n", None),
    ("运镜", 2600, "n", None),
    ("分镜", 3400, "n", None),
    ("赛博朋克", 2400, "nz", None),
    ("千禧年", 1800, "t", None),
    ("末班车", 2400, "n", None),
    ("北站", 2200, "ns", None),
    ("省城", 2400, "n", None),
    ("急诊室", 2200, "n", None),
    ("便利店", 4800, "n", None),
    ("雨夜", 2800, "t", None),
    ("霓虹灯", 3000, "n", None),
    ("老街", 2600, "n", None),
]

# Preferred modern spoken IME primary readings for a few high-frequency polyphones.
PRIMARY_CHAR_PY_OVERRIDE: dict[str, str] = {
    "的": "de",
    "了": "le",
    "着": "zhe",
    "得": "de",
    "地": "di",
    "长": "chang",
    "重": "zhong",
    "行": "xing",
    "乐": "le",
    "还": "hai",
    "为": "wei",
    "发": "fa",
    "没": "mei",
    "和": "he",
    "好": "hao",
    "觉": "jue",
    "查": "cha",
    "差": "cha",
    "调": "diao",
    "数": "shu",
    "都": "dou",
    "看": "kan",
    "干": "gan",
    "会": "hui",
    "给": "gei",
    "把": "ba",
    "中": "zhong",
    "只": "zhi",
    "过": "guo",
    "要": "yao",
    "说": "shuo",
    "正": "zheng",
    "分": "fen",
    "当": "dang",
    "相": "xiang",
    "便": "bian",
    "率": "lv",
    "传": "chuan",
    "参": "can",
    "藏": "cang",
    "称": "cheng",
    "处": "chu",
    "单": "dan",
    "倒": "dao",
    "度": "du",
    "恶": "e",
    "更": "geng",
    "供": "gong",
    "观": "guan",
    "划": "hua",
    "间": "jian",
    "将": "jiang",
    "降": "jiang",
    "教": "jiao",
    "结": "jie",
    "解": "jie",
    "禁": "jin",
    "尽": "jin",
    "卷": "juan",
    "卡": "ka",
    "空": "kong",
    "量": "liang",
    "露": "lu",
    "落": "luo",
    "难": "nan",
    "宁": "ning",
    "奇": "qi",
    "强": "qiang",
    "切": "qie",
    "亲": "qin",
    "曲": "qu",
    "任": "ren",
    "散": "san",
    "扫": "sao",
    "少": "shao",
    "省": "sheng",
    "盛": "sheng",
    "似": "si",
    "宿": "su",
    "弹": "dan",
    "提": "ti",
    "挑": "tiao",
    "吐": "tu",
    "系": "xi",
    "鲜": "xian",
    "校": "xiao",
    "兴": "xing",
    "血": "xue",
    "压": "ya",
    "应": "ying",
    "约": "yue",
    "载": "zai",
    "脏": "zang",
    "占": "zhan",
    "折": "zhe",
    "种": "zhong",
    "转": "zhuan",
    "钻": "zuan",
}


def gb2312_tier(ch: str) -> int:
    """0 = GB2312 Level 1 (3,755 everyday simplified chars), 1 = Level 2, 2 = extended/traditional."""
    try:
        b = ch.encode("gb2312")
        if len(b) == 2:
            if 0xB0 <= b[0] <= 0xD7:
                return 0
            if 0xD8 <= b[0] <= 0xF7:
                return 1
    except UnicodeEncodeError:
        pass
    return 2


def is_hanzi_char(c: str) -> bool:
    cp = ord(c)
    return 0x4E00 <= cp <= 0x9FFF


def is_hanzi_word(w: str) -> bool:
    return bool(w) and all(is_hanzi_char(c) for c in w)


def tone_to_ascii_ime(syl: str) -> str:
    """Convert toned pinyin syllable (e.g. 'lǜ', 'nǚ', 'zhàn', 'ér') into QWERTY IME ASCII."""
    s = syl.strip().lower()
    # Preserve ü after l/n as 'v' (standard Sogou / macOS Pinyin typing: lv, nv, lve, nve)
    # After j/q/x/y, ü is always typed as 'u'.
    nfd = unicodedata.normalize("NFD", s)
    # Detect diaeresis (\u0308) on u
    chars: list[str] = []
    i = 0
    while i < len(nfd):
        ch = nfd[i]
        has_diaeresis = False
        j = i + 1
        while j < len(nfd) and unicodedata.combining(nfd[j]):
            if nfd[j] == "\u0308":
                has_diaeresis = True
            j += 1
        if ch == "u" and has_diaeresis:
            prev = chars[-1] if chars else ""
            if prev in ("l", "n"):
                chars.append("v")
            else:
                chars.append("u")
        elif ch == "ɡ":
            chars.append("g")
        elif "a" <= ch <= "z":
            chars.append(ch)
        i = j
    out = "".join(chars)
    # Normalize rare 'm', 'n', 'ng' interjections to valid ASCII pinyin
    if out == "hm":
        return "heng"
    if out == "hng":
        return "heng"
    if out in ("m", "n", "ng"):
        return "en"
    return out


def load_char_pinyin(pinyin_txt: str) -> dict[str, str]:
    char_py: dict[str, str] = {}
    with open(pinyin_txt, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or ":" not in line:
                continue
            code_part, rest = line.split(":", 1)
            code_hex = code_part.strip()
            if not code_hex.startswith("U+"):
                continue
            cp = int(code_hex[2:], 16)
            ch = chr(cp)
            if not is_hanzi_char(ch):
                continue
            readings = rest.split("#")[0].strip().split(",")
            if not readings:
                continue
            py = tone_to_ascii_ime(readings[0])
            if py:
                char_py[ch] = py
    for ch, py in PRIMARY_CHAR_PY_OVERRIDE.items():
        char_py[ch] = py
    return char_py


def load_phrase_pinyin(large_pinyin_txt: str) -> dict[str, str]:
    phrase_py: dict[str, str] = {}
    with open(large_pinyin_txt, encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line or line.startswith("#") or ":" not in line:
                continue
            word, rest = line.split(":", 1)
            word = word.strip()
            if not (2 <= len(word) <= 7) or not is_hanzi_word(word):
                continue
            syls = [tone_to_ascii_ime(tok) for tok in rest.strip().split()]
            if len(syls) == len(word) and all(syls):
                phrase_py[word] = "'".join(syls)
    return phrase_py


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--sources", required=True, help="Directory with jieba_dict.txt, pinyin.txt, large_pinyin.txt")
    parser.add_argument("--out-dir", default="crates/vstruc-pack-screenlife/assets/ime")
    parser.add_argument("--min-freq", type=int, default=12, help="Minimum jieba frequency for multi-char words")
    args = parser.parse_args()

    char_py = load_char_pinyin(os.path.join(args.sources, "pinyin.txt"))
    phrase_py = load_phrase_pinyin(os.path.join(args.sources, "large_pinyin.txt"))

    # Load existing GB2312 baseline chars so no previously supported char is dropped
    old_pinyin_path = os.path.join(args.out_dir, "pinyin_dict.tsv")
    baseline_chars: set[str] = set()
    if os.path.exists(old_pinyin_path):
        with open(old_pinyin_path, encoding="utf-8") as f:
            for line in f:
                parts = line.strip().split("\t")
                if parts and len(parts[0]) == 1 and is_hanzi_char(parts[0]):
                    baseline_chars.add(parts[0])

    single_freq: dict[str, int] = defaultdict(int)
    word_char_boost: dict[str, int] = defaultdict(int)
    words: dict[str, tuple[int, str, str | None]] = {}

    with open(os.path.join(args.sources, "jieba_dict.txt"), encoding="utf-8") as f:
        for line in f:
            parts = line.strip().split()
            if len(parts) < 2:
                continue
            w = parts[0]
            freq = int(parts[1])
            pos = parts[2] if len(parts) >= 3 else "n"
            if not is_hanzi_word(w):
                continue
            if len(w) == 1:
                single_freq[w] = max(single_freq[w], freq)
            elif 2 <= len(w) <= 7:
                for ch in w:
                    word_char_boost[ch] += freq
                if freq >= args.min_freq:
                    prev = words.get(w)
                    if prev is None or freq > prev[0]:
                        words[w] = (freq, pos, None)

    # Apply curated modern supplement
    for w, freq, pos, py_ov in MODERN_SUPPLEMENT:
        prev = words.get(w)
        if prev is None or freq > prev[0]:
            words[w] = (freq, pos, py_ov)
        for ch in w:
            word_char_boost[ch] += freq

    # Build frequency-ranked single-character table (all baseline + jieba chars)
    all_chars = (baseline_chars | set(single_freq.keys()) | set(word_char_boost.keys())) & set(char_py.keys())
    char_rows: list[tuple[str, str, int]] = []
    for ch in all_chars:
        # Combine direct single-char frequency with a small share of word-membership frequency
        # so common morphemes like '办', '版', '站' rank far above rare GB2312 chars like '斑', '捌', '芭'.
        s_f = single_freq.get(ch, 0)
        w_f = word_char_boost.get(ch, 0)
        rank_freq = max(1, s_f + w_f // 15)
        # Keep true single-char frequency (>= 1) for Viterbi unigram scoring;
        # use rank_freq for candidate ordering!
        viterbi_freq = max(1, s_f if s_f > 0 else max(1, w_f // 60))
        char_rows.append((ch, char_py[ch], gb2312_tier(ch), rank_freq, viterbi_freq))

    # Sort by GB2312 tier (Level 1 everyday simplified first), then descending modern frequency
    char_rows.sort(key=lambda r: (r[2], -r[3], r[0]))

    os.makedirs(args.out_dir, exist_ok=True)
    pinyin_out = os.path.join(args.out_dir, "pinyin_dict.tsv")
    with open(pinyin_out, "w", encoding="utf-8", newline="\n") as f:
        for ch, py, _tier, _rank_f, vit_f in char_rows:
            f.write(f"{ch}\t{py}\t{vit_f}\n")

    # Build compact multi-char word table (omit pinyin column unless polyphone differs from default)
    word_rows: list[tuple[str, int, str, str | None]] = []
    override_count = 0
    for w, (freq, pos, explicit_py) in words.items():
        if not all(ch in char_py for ch in w):
            continue
        default_py = "'".join(char_py[ch] for ch in w)
        resolved_py = explicit_py or phrase_py.get(w)
        poly_col = None
        if resolved_py and resolved_py != default_py:
            poly_col = resolved_py
            override_count += 1
        word_rows.append((w, freq, pos, poly_col))

    word_rows.sort(key=lambda r: (-r[1], r[0]))

    words_out = os.path.join(args.out_dir, "words_dict.tsv")
    with open(words_out, "w", encoding="utf-8", newline="\n") as f:
        for w, freq, pos, poly_col in word_rows:
            if poly_col:
                f.write(f"{w}\t{freq}\t{pos}\t{poly_col}\n")
            else:
                f.write(f"{w}\t{freq}\t{pos}\n")

    notice_out = os.path.join(args.out_dir, "NOTICE.txt")
    with open(notice_out, "w", encoding="utf-8", newline="\n") as f:
        f.write(
            "Chinese IME lexicon assets in this directory are derived from MIT-licensed\n"
            "open-source datasets:\n"
            "  - fxsjy/jieba (dict.txt) — MIT License\n"
            "  - mozillazg/pinyin-data (pinyin.txt) — MIT License\n"
            "  - mozillazg/phrase-pinyin-data (large_pinyin.txt) — MIT License\n"
            "Regenerate with scripts/build_ime_lexicon.py.\n"
        )

    print(f"Wrote {len(char_rows)} chars -> {pinyin_out} ({os.path.getsize(pinyin_out) / 1024:.1f} KB)")
    print(
        f"Wrote {len(word_rows)} words ({override_count} polyphone overrides) -> "
        f"{words_out} ({os.path.getsize(words_out) / 1024:.1f} KB)"
    )


if __name__ == "__main__":
    main()
