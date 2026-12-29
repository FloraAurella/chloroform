//! Pure-Rust Chinese Word Tokenizer (DAG + Viterbi) & Semantic Typing-Coherence Grouper.
//!
//! Backed by embedded MIT-licensed open-source Chinese lexicons:
//! - `assets/ime/pinyin_dict.tsv`: 12,067 CJK characters tiered by GB2312 Level-1/2 & modern frequency
//! - `assets/ime/words_dict.tsv`: ~90,000 Chinese words with corpus frequency, ICTCLAS POS tags,
//!   and 1,660+ polyphone pinyin overrides.
//!
//! Two-stage pipeline for natural Chinese IME simulation:
//! 1. **Lexical segmentation** (`tokenize_chinese_run`): DAG prefix pruning + backward Viterbi
//!    maximum-probability dynamic programming so words are never broken mid-morpheme
//!    (e.g. `站台复原图` -> `["站台", "复原图"]`, never `["站", "台复", "原图"]`).
//! 2. **Typing-coherence grouping** (`group_tokens_for_typing`): globally optimal DP over word
//!    boundaries using POS cohesion, syntactic particles (`的/了/着/并/把/被`), discourse pivots
//!    (`但是/而且/然后/顺便`), and comfortable 3–8 character IME burst spans.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const PINYIN_TSV: &str = include_str!("../assets/ime/pinyin_dict.tsv");
const WORDS_TSV: &str = include_str!("../assets/ime/words_dict.tsv");

const MAX_WORD_CHARS: usize = 7;
/// Top high-frequency words indexed for microsecond partial-pinyin candidate lookups.
const CANDIDATE_INDEX_WORD_LIMIT: usize = 32_000;
const MAX_WORDS_PER_FIRST_SYL: usize = 420;

#[derive(Debug, Clone, Copy)]
pub(crate) struct WordEntry {
    pub freq: u32,
    pub pos: &'static str,
    pub poly_py: Option<&'static str>,
}

#[derive(Debug, Clone)]
pub(crate) struct IndexedWord {
    pub word: &'static str,
    pub py: String,
    pub syl_count: u8,
}

pub(crate) struct Lexicon {
    pub char_to_py: HashMap<char, &'static str>,
    pub char_freq: HashMap<char, u32>,
    /// Characters per syllable, pre-sorted by GB2312 tier + descending modern frequency.
    pub py_to_chars: HashMap<&'static str, Vec<char>>,
    /// All ~90k multi-character words (zero-copy slices of `WORDS_TSV`).
    pub words: HashMap<&'static str, WordEntry>,
    /// All proper prefixes of words in `words` for fast DAG construction.
    pub prefixes: HashSet<&'static str>,
    /// Total unigram frequency mass across characters + words (for log-probability Viterbi DP).
    pub log_total_freq: f64,
    /// Exact pinyin -> high-frequency words (sorted descending by frequency).
    pub py_to_words: HashMap<String, Vec<&'static str>>,
    /// First syllable -> high-frequency words with resolved pinyin (for fast partial-pinyin matching).
    pub words_by_first_syl: HashMap<&'static str, Vec<IndexedWord>>,
}

static LEXICON: OnceLock<Lexicon> = OnceLock::new();

pub(crate) fn lexicon() -> &'static Lexicon {
    LEXICON.get_or_init(load_lexicon)
}

fn load_lexicon() -> Lexicon {
    let mut char_to_py = HashMap::with_capacity(13_000);
    let mut char_freq = HashMap::with_capacity(13_000);
    let mut py_to_chars: HashMap<&'static str, Vec<char>> = HashMap::with_capacity(450);
    let mut total_freq: u64 = 0;

    for line in PINYIN_TSV.lines() {
        let mut parts = line.split('\t');
        let Some(ch_s) = parts.next() else {
            continue;
        };
        let Some(py) = parts.next().map(str::trim) else {
            continue;
        };
        if py.is_empty() {
            continue;
        }
        let Some(ch) = ch_s.chars().next() else {
            continue;
        };
        let freq: u32 = parts
            .next()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(1)
            .max(1);

        char_to_py.entry(ch).or_insert(py);
        char_freq.entry(ch).or_insert(freq);
        py_to_chars.entry(py).or_default().push(ch);
        total_freq += freq as u64;
    }

    let mut words = HashMap::with_capacity(95_000);
    let mut prefixes = HashSet::with_capacity(130_000);
    let mut py_to_words: HashMap<String, Vec<&'static str>> = HashMap::with_capacity(28_000);
    let mut words_by_first_syl: HashMap<&'static str, Vec<IndexedWord>> =
        HashMap::with_capacity(450);

    let mut indexed_count = 0usize;
    for line in WORDS_TSV.lines() {
        let mut parts = line.split('\t');
        let Some(word) = parts.next() else {
            continue;
        };
        if word.is_empty() {
            continue;
        }
        let Some(freq) = parts.next().and_then(|s| s.trim().parse::<u32>().ok()) else {
            continue;
        };
        let pos = parts
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("n");
        let poly_py = parts.next().map(str::trim).filter(|s| !s.is_empty());

        let freq = freq.max(1);
        words.insert(word, WordEntry { freq, pos, poly_py });
        total_freq += freq as u64;

        // Register all UTF-8 prefixes (zero-copy slices of WORDS_TSV)
        for (byte_idx, _) in word.char_indices().skip(1) {
            prefixes.insert(&word[..byte_idx]);
        }
        prefixes.insert(word);

        // Index top high-frequency words (plus polyphone overrides) for fast IME candidate search
        if indexed_count < CANDIDATE_INDEX_WORD_LIMIT || poly_py.is_some() {
            let resolved_py = match poly_py {
                Some(p) => p.to_string(),
                None => resolve_default_pinyin(word, &char_to_py),
            };
            let syl_count = word.chars().count().min(255) as u8;
            if let Some(first_syl) = resolved_py.split('\'').next() {
                // Borrow static first_syl from `char_to_py` or `poly_py` when possible
                let static_first_syl = word
                    .chars()
                    .next()
                    .and_then(|c| char_to_py.get(&c).copied())
                    .filter(|&default_s| default_s == first_syl)
                    .or_else(|| poly_py.and_then(|p| p.split('\'').next()));

                if let Some(s0) = static_first_syl {
                    let bucket = words_by_first_syl.entry(s0).or_default();
                    if bucket.len() < MAX_WORDS_PER_FIRST_SYL {
                        bucket.push(IndexedWord {
                            word,
                            py: resolved_py.clone(),
                            syl_count,
                        });
                    }
                }
            }
            if indexed_count < CANDIDATE_INDEX_WORD_LIMIT {
                let entry = py_to_words.entry(resolved_py).or_default();
                if entry.len() < 8 {
                    entry.push(word);
                }
            }
            indexed_count += 1;
        }
    }

    Lexicon {
        char_to_py,
        char_freq,
        py_to_chars,
        words,
        prefixes,
        log_total_freq: (total_freq.max(1) as f64).ln(),
        py_to_words,
        words_by_first_syl,
    }
}

fn resolve_default_pinyin(word: &str, char_to_py: &HashMap<char, &'static str>) -> String {
    let mut out = String::with_capacity(word.len() * 2);
    for (idx, ch) in word.chars().enumerate() {
        if idx > 0 {
            out.push('\'');
        }
        out.push_str(char_to_py.get(&ch).copied().unwrap_or("a"));
    }
    out
}

pub fn is_hanzi(ch: char) -> bool {
    matches!(ch as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF)
}

/// Resolve a word's pinyin using polyphone overrides when present, otherwise per-character primary pinyin.
pub fn resolve_word_pinyin(word: &str) -> String {
    let lex = lexicon();
    if let Some(entry) = lex.words.get(word) {
        if let Some(poly) = entry.poly_py {
            return poly.to_string();
        }
    }
    resolve_default_pinyin(word, &lex.char_to_py)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordToken {
    pub text: String,
    pub pinyin: String,
    pub pos: &'static str,
    pub freq: u32,
    pub char_len: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SentenceToken {
    Literal(String),
    Word(WordToken),
}

/// Pure-Rust DAG + backward Viterbi maximum-probability tokenizer for a contiguous Hanzi string.
pub fn tokenize_chinese_run(run: &str) -> Vec<WordToken> {
    if run.is_empty() {
        return Vec::new();
    }
    let lex = lexicon();
    let mut byte_offsets: Vec<usize> = run.char_indices().map(|(idx, _)| idx).collect();
    byte_offsets.push(run.len());
    let n = byte_offsets.len() - 1;
    let chars: Vec<char> = run.chars().collect();

    // 1. Build DAG using prefix pruning
    let mut dag: Vec<Vec<usize>> = Vec::with_capacity(n);
    for i in 0..n {
        let mut ends = Vec::with_capacity(4);
        ends.push(i + 1); // single-char fallback is always legal
        let max_j = (i + MAX_WORD_CHARS).min(n);
        for j in (i + 2)..=max_j {
            let slice = &run[byte_offsets[i]..byte_offsets[j]];
            if lex.words.contains_key(slice) {
                ends.push(j);
            }
            if !lex.prefixes.contains(slice) {
                break;
            }
        }
        dag.push(ends);
    }

    // 2. Backward Viterbi DP maximizing sum of log unigram probabilities
    let mut route: Vec<(f64, usize)> = vec![(0.0, n); n + 1];
    for i in (0..n).rev() {
        let mut best_score = f64::NEG_INFINITY;
        let mut best_end = i + 1;
        for &j in &dag[i] {
            let freq = if j == i + 1 {
                lex.char_freq.get(&chars[i]).copied().unwrap_or(1)
            } else {
                let slice = &run[byte_offsets[i]..byte_offsets[j]];
                lex.words.get(slice).map(|e| e.freq).unwrap_or(1)
            };
            let score = (freq.max(1) as f64).ln() - lex.log_total_freq + route[j].0;
            if score > best_score {
                best_score = score;
                best_end = j;
            }
        }
        route[i] = (best_score, best_end);
    }

    // 3. Reconstruct optimal word tokens with polyphone-aware pinyin & POS
    let mut out = Vec::with_capacity(n);
    let mut i = 0usize;
    while i < n {
        let j = route[i].1.max(i + 1).min(n);
        let slice = &run[byte_offsets[i]..byte_offsets[j]];
        let char_len = j - i;
        let (freq, pos, pinyin) = if char_len > 1 {
            if let Some(entry) = lex.words.get(slice) {
                let py = match entry.poly_py {
                    Some(p) => p.to_string(),
                    None => resolve_default_pinyin(slice, &lex.char_to_py),
                };
                (entry.freq, entry.pos, py)
            } else {
                (1, "n", resolve_default_pinyin(slice, &lex.char_to_py))
            }
        } else {
            let ch = chars[i];
            let freq = lex.char_freq.get(&ch).copied().unwrap_or(1);
            let py = lex.char_to_py.get(&ch).copied().unwrap_or("a").to_string();
            (freq, single_char_pos(ch), py)
        };
        out.push(WordToken {
            text: slice.to_string(),
            pinyin,
            pos,
            freq,
            char_len,
        });
        i = j;
    }

    out
}

/// Tokenize a mixed Chinese / ASCII / punctuation sentence into literal spans and Chinese `WordToken`s.
pub fn tokenize_sentence(text: &str) -> Vec<SentenceToken> {
    let mut out = Vec::new();
    let mut idx = 0usize;
    let bytes = text.as_bytes();
    while idx < bytes.len() {
        let ch = text[idx..].chars().next().unwrap();
        if is_hanzi(ch) {
            let start = idx;
            while idx < bytes.len() {
                let c = text[idx..].chars().next().unwrap();
                if !is_hanzi(c) {
                    break;
                }
                idx += c.len_utf8();
            }
            for tok in tokenize_chinese_run(&text[start..idx]) {
                out.push(SentenceToken::Word(tok));
            }
        } else {
            let start = idx;
            while idx < bytes.len() {
                let c = text[idx..].chars().next().unwrap();
                if is_hanzi(c) {
                    break;
                }
                idx += c.len_utf8();
            }
            out.push(SentenceToken::Literal(text[start..idx].to_string()));
        }
    }
    out
}

fn single_char_pos(ch: char) -> &'static str {
    match ch {
        '的' | '地' | '得' | '了' | '着' | '过' | '之' => "u",
        '吗' | '呢' | '吧' | '啊' | '呀' | '啦' | '哦' | '嘛' | '呗' => "y",
        '和' | '与' | '及' | '并' | '但' | '而' | '或' => "c",
        '把' | '被' | '在' | '从' | '向' | '往' | '给' | '对' | '跟' | '为' | '比' | '按'
        | '用' | '以' | '将' | '让' | '叫' => "p",
        '不' | '没' | '别' | '很' | '太' | '最' | '再' | '又' | '也' | '都' | '就' | '才'
        | '只' | '还' | '更' | '已' | '刚' | '正' | '先' | '却' => "d",
        '我' | '你' | '他' | '她' | '它' | '这' | '那' | '谁' | '哪' | '每' | '各' => {
            "r"
        }
        '一' | '二' | '两' | '三' | '四' | '五' | '六' | '七' | '八' | '九' | '十' | '百'
        | '千' | '万' | '几' | '半' => "m",
        '个' | '张' | '条' | '次' | '遍' | '种' | '份' | '段' | '套' | '台' | '辆' | '件'
        | '句' | '字' | '页' | '行' | '帧' | '秒' | '分' | '年' | '月' | '日' | '天' => {
            "q"
        }
        '是' | '有' | '看' | '查' | '写' | '打' | '说' | '做' | '找' | '问' | '发' | '改'
        | '跑' | '去' | '来' | '帮' | '想' | '要' | '能' | '会' | '请' => "v",
        _ => "n",
    }
}

/// Configuration for natural human Chinese IME typing-coherence grouping.
#[derive(Debug, Clone, Copy)]
pub struct TypingCoherenceConfig {
    /// Preferred upper length of a single continuous Pinyin typing burst (default 6 Hanzi).
    pub soft_max_chars: usize,
    /// Hard upper length of a single continuous Pinyin typing burst (default 8 Hanzi),
    /// ensuring the floating candidate popup remains readable inside narrow windows.
    pub hard_max_chars: usize,
}

impl Default for TypingCoherenceConfig {
    fn default() -> Self {
        Self {
            soft_max_chars: 6,
            hard_max_chars: 8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypingBurst {
    pub text: String,
    pub pinyin: String,
    pub words: Vec<WordToken>,
}

fn is_left_attach_particle(tok: &WordToken) -> bool {
    matches!(
        tok.text.as_str(),
        "的" | "了"
            | "着"
            | "过"
            | "吗"
            | "呢"
            | "吧"
            | "啊"
            | "呀"
            | "啦"
            | "哦"
            | "嘛"
            | "呗"
            | "地"
            | "得"
            | "们"
    )
}

fn is_modal_end_particle(tok: &WordToken) -> bool {
    matches!(
        tok.text.as_str(),
        "吗" | "呢" | "吧" | "啊" | "呀" | "啦" | "哦" | "嘛" | "呗"
    )
}

fn is_right_attach_prefix(tok: &WordToken) -> bool {
    tok.char_len == 1
        && matches!(
            tok.text.as_str(),
            "不" | "没"
                | "别"
                | "很"
                | "太"
                | "最"
                | "再"
                | "又"
                | "也"
                | "都"
                | "就"
                | "才"
                | "并"
                | "把"
                | "被"
                | "给"
                | "在"
                | "从"
                | "向"
                | "往"
                | "跟"
                | "对"
                | "让"
                | "将"
                | "以"
                | "为"
                | "用"
                | "按"
                | "拿"
                | "比"
                | "替"
                | "帮"
                | "请"
                | "要"
                | "想"
                | "会"
                | "能"
                | "可"
                | "先"
                | "刚"
                | "正"
                | "还"
                | "已"
                | "更"
                | "只"
                | "挺"
                | "真"
                | "蛮"
                | "来"
                | "去"
                | "但"
                | "却"
                | "而"
                | "每"
                | "各"
                | "这"
                | "那"
        )
}

fn is_clause_conjunction(tok: &WordToken) -> bool {
    matches!(
        tok.text.as_str(),
        "但是"
            | "不过"
            | "而且"
            | "然后"
            | "所以"
            | "因为"
            | "如果"
            | "虽然"
            | "否则"
            | "同时"
            | "顺便"
            | "另外"
            | "并且"
            | "以及"
            | "或者"
            | "还是"
            | "接着"
            | "于是"
            | "因此"
            | "甚至"
            | "而是"
            | "只是"
            | "可是"
            | "并"
            | "但"
            | "却"
            | "而"
            | "除非"
            | "只要"
            | "既然"
            | "尽管"
    )
}

fn is_coord_conjunction(tok: &WordToken) -> bool {
    matches!(tok.text.as_str(), "和" | "与" | "及" | "跟")
}

fn is_demonstrative_det(tok: &WordToken) -> bool {
    matches!(
        tok.text.as_str(),
        "这个"
            | "那个"
            | "这段"
            | "这些"
            | "那些"
            | "这种"
            | "那种"
            | "每个"
            | "各个"
            | "某个"
            | "这一"
            | "那一"
            | "所有"
            | "全部"
    )
}

fn is_preposition_pivot(tok: &WordToken) -> bool {
    tok.pos == "p"
        || matches!(
            tok.text.as_str(),
            "在" | "从"
                | "把"
                | "被"
                | "对"
                | "向"
                | "往"
                | "给"
                | "按"
                | "用"
                | "关于"
                | "根据"
                | "通过"
                | "按照"
                | "针对"
                | "随着"
        )
}

fn is_localizer_end(tok: &WordToken) -> bool {
    tok.pos == "f"
        || matches!(
            tok.text.as_str(),
            "下" | "中"
                | "里"
                | "内"
                | "外"
                | "上"
                | "前"
                | "后"
                | "时"
                | "时候"
                | "之后"
                | "之前"
                | "以后"
                | "以前"
        )
}

fn is_pronoun(tok: &WordToken) -> bool {
    tok.pos.starts_with('r')
        || matches!(
            tok.text.as_str(),
            "帮我" | "给我" | "让我" | "告诉我" | "这一版" | "上一版" | "下一版"
        )
}

fn is_verb(tok: &WordToken) -> bool {
    tok.pos.starts_with('v')
}

fn is_noun_like(tok: &WordToken) -> bool {
    tok.pos.starts_with('n') || matches!(tok.pos, "vn" | "s" | "t" | "f" | "l")
}

fn is_adverb(tok: &WordToken) -> bool {
    tok.pos.starts_with('d') || tok.pos == "ad"
}

fn is_num_or_quant(tok: &WordToken) -> bool {
    tok.pos == "m" || tok.pos == "q" || tok.pos == "mq"
}

fn is_modifier(tok: &WordToken) -> bool {
    tok.pos.starts_with('a') || matches!(tok.pos, "b" | "z" | "m" | "q" | "mq")
}

/// Globally optimal DP burst grouper that merges tokenized Chinese words into natural,
/// semantically coherent human IME typing bursts (typically 3–7 Hanzi per Space commit).
pub fn group_tokens_for_typing(
    tokens: &[WordToken],
    cfg: TypingCoherenceConfig,
) -> Vec<TypingBurst> {
    let m = tokens.len();
    if m == 0 {
        return Vec::new();
    }

    // Prefix sum of character counts for O(1) span length queries
    let mut prefix_chars = vec![0usize; m + 1];
    for i in 0..m {
        prefix_chars[i + 1] = prefix_chars[i] + tokens[i].char_len;
    }

    let mut dp_cost = vec![f64::INFINITY; m + 1];
    let mut dp_prev = vec![0usize; m + 1];
    dp_cost[0] = 0.0;

    for b in 1..=m {
        for a in (0..b).rev() {
            let span_chars = prefix_chars[b] - prefix_chars[a];
            if span_chars > cfg.hard_max_chars && b > a + 1 {
                break;
            }
            if !dp_cost[a].is_finite() {
                continue;
            }
            let cost = dp_cost[a] + burst_span_cost(tokens, &prefix_chars, a, b, m, cfg);
            if cost < dp_cost[b] {
                dp_cost[b] = cost;
                dp_prev[b] = a;
            }
        }
    }

    // Reconstruct optimal burst spans
    let mut spans = Vec::new();
    let mut cur = m;
    while cur > 0 {
        let prev = dp_prev[cur];
        spans.push((prev, cur));
        cur = prev;
    }
    spans.reverse();

    spans
        .into_iter()
        .map(|(a, b)| {
            let slice = &tokens[a..b];
            let mut text = String::new();
            let mut pinyin = String::new();
            for (idx, tok) in slice.iter().enumerate() {
                text.push_str(&tok.text);
                if idx > 0 {
                    pinyin.push('\'');
                }
                pinyin.push_str(&tok.pinyin);
            }
            TypingBurst {
                text,
                pinyin,
                words: slice.to_vec(),
            }
        })
        .collect()
}

fn burst_span_cost(
    tokens: &[WordToken],
    prefix_chars: &[usize],
    a: usize,
    b: usize,
    m: usize,
    cfg: TypingCoherenceConfig,
) -> f64 {
    let span_chars = prefix_chars[b] - prefix_chars[a];
    // Per-commit overhead encourages fluent phrase-level bursts instead of chopping every 2 chars.
    let mut cost = 2.0;

    // 1. Length naturalness curve (sweet spot: 3–6 Hanzi per Space commit)
    if a == 0 && b == m && span_chars <= cfg.soft_max_chars {
        // A short self-contained clause between punctuation is almost always typed in one breath
        cost -= 1.5;
    } else {
        cost += match span_chars {
            1 => 9.5,
            2 => 2.4,
            3 => 0.45,
            4 | 5 => 0.0,
            6 => 0.35,
            7 => 2.3,
            _ => 4.8,
        };
    }

    // 2. Boundary syntax rules
    // Never start a burst with a particle like `的/了/吗/吧` or a 1-char postposition (`下/中/里/内/外/时`)
    if a > 0 && is_left_attach_particle(&tokens[a]) {
        cost += 16.0;
    } else if a > 0
        && tokens[a].char_len == 1
        && matches!(
            tokens[a].text.as_str(),
            "下" | "中" | "里" | "内" | "外" | "时"
        )
    {
        cost += 12.0;
    }
    // Never end a burst on a dangling 1-char forward-leaning prefix like `并/被/把/只/不/来`
    if b < m && is_right_attach_prefix(&tokens[b - 1]) {
        cost += 11.0;
    }
    // Never leave a coordinating conjunction (`和/与/及`) stranded at start or end of a burst
    if a > 0 && is_coord_conjunction(&tokens[a]) && b > a + 1 {
        cost += 2.5;
    }
    if b < m && is_coord_conjunction(&tokens[b - 1]) {
        cost += 8.0;
    }
    // Never end a burst on a demonstrative determiner (`这个`, `那个`, `这段`) before a noun
    if b < m && is_demonstrative_det(&tokens[b - 1]) && is_noun_like(&tokens[b]) {
        cost += 6.5;
    }
    // Natural pause right after a long modifier ending in `的` (e.g. `北站末班车的 | 监控时间`)
    if tokens[b - 1].text == "的" && span_chars >= 4 && b < m {
        cost -= 1.6;
    }
    // Natural pause right after a localizer/postposition (`在并发请求下 | ...`, `打字的时候 | ...`)
    if is_localizer_end(&tokens[b - 1]) && span_chars >= 4 && b < m {
        cost -= 1.6;
    }
    // Natural pause right after a modal end particle (`吗/呢/吧/啊`)
    if is_modal_end_particle(&tokens[b - 1]) {
        cost -= 1.8;
    }
    // Starting cleanly on a clause conjunction (`并生成`, `但是我们`, `而是根据`) or preposition (`在并发请求下`)
    if a > 0 && is_clause_conjunction(&tokens[a]) {
        cost -= 1.2;
    } else if a > 0 && is_preposition_pivot(&tokens[a]) {
        cost -= 0.9;
    }

    // 3. Internal cohesion & boundary-crossing rules across adjacent tokens inside [a..b]
    for k in a..(b - 1) {
        let left = &tokens[k];
        let right = &tokens[k + 1];
        let left_chars_so_far = prefix_chars[k + 1] - prefix_chars[a];

        // Crossing a clause conjunction inside a burst (e.g. `...时间但是...`): strong split cue
        if is_clause_conjunction(right) {
            cost += 7.5;
            continue;
        }
        // Crossing a modal particle inside a burst (e.g. `...吧我们...`): strong split cue
        if is_modal_end_particle(left) {
            cost += 8.0;
            continue;
        }
        // Noun followed by a new prepositional phrase (`接口 | 在并发请求下`): prefer starting a fresh burst at the preposition
        if is_noun_like(left) && is_preposition_pivot(right) && left_chars_so_far >= 2 {
            cost += 3.8;
            continue;
        }
        // Localizer ending a prepositional phrase before an adverb/verb (`请求下 | 偶尔`): prefer splitting after localizer
        if is_localizer_end(left) && !is_left_attach_particle(right) && left_chars_so_far >= 3 {
            cost += 3.2;
            continue;
        }
        // Demonstrative determiner tightly binds to its following noun (`这个` + `接口`)
        if is_demonstrative_det(left) && is_noun_like(right) {
            cost -= 2.2;
            continue;
        }

        // `的` inside a burst: tight for short `X的Y` (`打字的时候` = 5, `被证明的消息` = 6),
        // but prefer splitting right after `的` when the modifier before `的` is already long (>= 4 chars)
        if left.text == "的" {
            let before_de = prefix_chars[k] - prefix_chars[a];
            if before_de >= 4 {
                cost += 4.5;
            } else if span_chars <= cfg.soft_max_chars {
                cost -= 1.4;
            }
            continue;
        }

        // Right is a particle (`的/了/着/过/吗/呢/吧`): tightly binds to `left`
        if is_left_attach_particle(right) {
            cost -= 2.4;
            continue;
        }
        // Left is a 1-char right-attach prefix (`并/被/把/只/不/来/...`): tightly binds to `right`
        if is_right_attach_prefix(left) {
            cost -= 2.4;
            continue;
        }
        // Coordinating conjunction (`句意` + `和` + `词义`)
        if is_coord_conjunction(left) || is_coord_conjunction(right) {
            cost -= 1.6;
            continue;
        }

        // Syntactic phrase cohesion bonuses
        if is_pronoun(left) && is_verb(right) {
            // `帮我` + `查一下`, `我们` + `打字`
            cost -= 1.6;
        } else if is_verb(left) && (right.text == "一下" || is_num_or_quant(right)) {
            // `查` + `一下`, `生成` + `一张`, `打` + `两个`
            cost -= 1.9;
        } else if is_verb(left) && is_verb(right) && left_chars_so_far <= 2 {
            // `帮我` + `查一下`, `帮我` + `生成`, `来` + `打字`
            cost -= 1.5;
        } else if is_adverb(left) && (is_verb(right) || is_modifier(right) || is_adverb(right)) {
            // `可能` + `不是`, `顺便` + `把`, `已经` + `完成`
            cost -= 1.4;
        } else if (is_noun_like(left) || is_modifier(left)) && is_noun_like(right) {
            // `北站` + `末班车`, `监控` + `时间`, `站台` + `复原图`, `夜景` + `图片`, `两个` + `字`
            cost -= 1.6;
        } else if is_verb(left) && is_noun_like(right) {
            if left_chars_so_far >= 4 {
                // Already finished a full verb phrase (e.g. `帮我查一下` before `北站...`) — natural pause!
                cost += 2.2;
            } else {
                // Compact verb-object (`搜索` + `黎曼猜想`, `表示` + `句意`, `生成` + `图片`)
                cost -= 1.1;
            }
        } else if is_noun_like(left) && is_verb(right) && left_chars_so_far >= 3 {
            // Subject/topic -> predicate shift after a 3+ char noun phrase (e.g. `黎曼猜想 | 被证明`)
            cost += 1.6;
        }
    }

    cost
}

#[cfg(test)]
mod tests {
    use super::*;

    fn burst_texts(sentence: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur_words = Vec::new();
        let cfg = TypingCoherenceConfig::default();
        for tok in tokenize_sentence(sentence) {
            match tok {
                SentenceToken::Word(w) => cur_words.push(w),
                SentenceToken::Literal(lit) => {
                    if !cur_words.is_empty() {
                        for b in group_tokens_for_typing(&cur_words, cfg) {
                            out.push(b.text);
                        }
                        cur_words.clear();
                    }
                    out.push(lit);
                }
            }
        }
        if !cur_words.is_empty() {
            for b in group_tokens_for_typing(&cur_words, cfg) {
                out.push(b.text);
            }
        }
        out
    }

    #[test]
    fn viterbi_tokenizer_preserves_words_and_polyphones() {
        let toks = tokenize_chinese_run("帮我查一下北站末班车的监控时间");
        let words: Vec<&str> = toks.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(
            words,
            vec!["帮我", "查一下", "北站", "末班车", "的", "监控", "时间"]
        );

        let toks2 = tokenize_chinese_run("并生成站台复原图");
        let words2: Vec<&str> = toks2.iter().map(|t| t.text.as_str()).collect();
        assert_eq!(words2, vec!["并", "生成", "站台", "复原图"]);

        assert_eq!(resolve_word_pinyin("银行"), "yin'hang");
        assert_eq!(resolve_word_pinyin("音乐"), "yin'yue");
        assert_eq!(resolve_word_pinyin("重新"), "chong'xin");
        assert_eq!(resolve_word_pinyin("重要"), "zhong'yao");
        assert_eq!(resolve_word_pinyin("长大"), "zhang'da");
        assert_eq!(resolve_word_pinyin("复原图"), "fu'yuan'tu");
    }

    #[test]
    fn typing_coherence_groups_natural_semantic_bursts_without_broken_words() {
        let bursts = burst_texts("帮我查一下北站末班车的监控时间，并生成站台复原图");
        // Must NEVER produce broken fragments like "台复" or "并生"
        assert!(!bursts
            .iter()
            .any(|b| b == "台复" || b == "并生" || b == "站"));
        // Must group into natural multi-word phrases (3-6 chars), not choppy 2-char splits
        assert_eq!(
            bursts,
            vec![
                "帮我查一下",
                "北站末班车的",
                "监控时间",
                "，",
                "并生成",
                "站台复原图"
            ]
        );

        let bursts2 = burst_texts("搜索黎曼猜想被证明的消息");
        assert!(
            bursts2.len() <= 3,
            "expected 2-3 fluent semantic bursts, got {bursts2:?}"
        );
        assert!(
            bursts2.iter().any(|b| b.contains("黎曼猜想")),
            "proper noun 黎曼猜想 must stay intact: {bursts2:?}"
        );

        let bursts3 = burst_texts(
            "一般我们打字的时候可能不是一次只打两个字，而是根据一句话表示的句意和词义来打字",
        );
        // No 1-char Chinese bursts allowed anywhere in this long colloquial sentence
        for b in &bursts3 {
            if b.chars().all(is_hanzi) {
                let len = b.chars().count();
                assert!(
                    (2..=8).contains(&len),
                    "unnatural burst length {len} for '{b}' in {bursts3:?}"
                );
            }
        }
        // Average Hanzi burst length must be meaningfully > 3.5 (not fixed 2-char chunking!)
        let hanzi_bursts: Vec<&String> =
            bursts3.iter().filter(|b| b.chars().all(is_hanzi)).collect();
        let avg_len: f32 = hanzi_bursts
            .iter()
            .map(|b| b.chars().count() as f32)
            .sum::<f32>()
            / hanzi_bursts.len() as f32;
        assert!(
            avg_len >= 3.5,
            "expected natural phrase-level average burst length >= 3.5, got {avg_len:.2}: {bursts3:?}"
        );

        let bursts4 = burst_texts("为什么这个接口在并发请求下偶尔会返回空数组？");
        assert_eq!(
            bursts4,
            vec![
                "为什么这个接口",
                "在并发请求下",
                "偶尔会返回",
                "空数组",
                "？"
            ]
        );
    }

    #[test]
    fn gb2312_frequency_ranking_puts_common_chars_first() {
        let lex = lexicon();
        let ba = &lex.py_to_chars["ba"];
        assert_eq!(ba[0], '把');
        assert_eq!(ba[1], '吧');
        let ban = &lex.py_to_chars["ban"];
        assert_eq!(ban[0], '办');
        assert_eq!(ban[1], '半');
        let bang = &lex.py_to_chars["bang"];
        assert_eq!(bang[0], '帮');
    }
}
