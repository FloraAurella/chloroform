use crate::schema::{InputEditOp, InputEditOpKind, SogouPhrase};
use crate::tokenizer::{
    group_tokens_for_typing, lexicon, resolve_word_pinyin, tokenize_sentence, SentenceToken,
    TypingCoherenceConfig,
};
use unicode_segmentation::UnicodeSegmentation;

pub use crate::tokenizer::is_hanzi;

pub fn contains_hanzi(text: &str) -> bool {
    text.chars().any(is_hanzi)
}

pub fn lookup_char_pinyin(ch: char) -> Option<&'static str> {
    lexicon().char_to_py.get(&ch).copied()
}

pub fn lookup_phrase_pinyin(phrase: &str) -> Option<String> {
    let lex = lexicon();
    if lex.words.contains_key(phrase) {
        Some(resolve_word_pinyin(phrase))
    } else {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImeSegment {
    /// Non-Hanzi literal text (ASCII, numbers, punctuation, whitespace) inserted directly.
    Literal(String),
    /// Semantically coherent Chinese typing burst expanded into progressive Pinyin typing + floating IME candidates.
    Chinese {
        text: String,
        pinyin: String,
        candidates: Vec<String>,
    },
}

/// Segments any mixed Chinese/English/punctuation sentence using the pure-Rust DAG+Viterbi
/// Chinese word tokenizer followed by the semantic typing-coherence burst grouper.
///
/// Unlike fixed 2-character mechanical chunking, this keeps real lexical words intact and
/// groups cohesive multi-word phrases (typically 3–7 Hanzi per Space commit) so typing cadence
/// mirrors how native Chinese typists compose clauses in Pinyin IMEs.
pub fn segment_text_for_ime(text: &str) -> Vec<ImeSegment> {
    segment_text_for_ime_with_config(text, TypingCoherenceConfig::default())
}

pub fn segment_text_for_ime_with_config(text: &str, cfg: TypingCoherenceConfig) -> Vec<ImeSegment> {
    let mut out = Vec::new();
    let mut run_words = Vec::new();

    let flush_run = |run_words: &mut Vec<crate::tokenizer::WordToken>,
                     out: &mut Vec<ImeSegment>| {
        if run_words.is_empty() {
            return;
        }
        for burst in group_tokens_for_typing(run_words, cfg) {
            let candidates = build_candidates(&burst.text, &burst.pinyin);
            out.push(ImeSegment::Chinese {
                text: burst.text,
                pinyin: burst.pinyin,
                candidates,
            });
        }
        run_words.clear();
    };

    for tok in tokenize_sentence(text) {
        match tok {
            SentenceToken::Word(w) => run_words.push(w),
            SentenceToken::Literal(lit) => {
                flush_run(&mut run_words, &mut out);
                out.push(ImeSegment::Literal(lit));
            }
        }
    }
    flush_run(&mut run_words, &mut out);
    out
}

fn build_candidates(target: &str, pinyin: &str) -> Vec<String> {
    candidates_for_partial_pinyin(pinyin, target, pinyin)
}

/// Convert arbitrary text directly into `SogouPhrase` chunks for inspection or custom expansion.
pub fn text_to_sogou_phrases(text: &str) -> Vec<SogouPhrase> {
    segment_text_for_ime(text)
        .into_iter()
        .filter_map(|seg| match seg {
            ImeSegment::Chinese {
                text,
                pinyin,
                candidates,
            } => Some(SogouPhrase {
                py: pinyin,
                text,
                alts: candidates.into_iter().skip(1).collect(),
                typo: None,
            }),
            ImeSegment::Literal(_) => None,
        })
        .collect()
}

const INITIAL_COMMON_CHARS: &[(&str, &[&str])] = &[
    ("a", &["啊", "爱", "安", "按", "暗"]),
    ("b", &["不", "把", "被", "吧", "比"]),
    ("c", &["从", "才", "出", "次", "查"]),
    ("d", &["的", "到", "大", "对", "点"]),
    ("e", &["嗯", "而", "二", "儿", "额"]),
    ("f", &["发", "分", "方", "放", "风"]),
    ("g", &["个", "过", "给", "高", "更"]),
    ("h", &["好", "和", "很", "还", "会"]),
    ("j", &["就", "进", "见", "几", "家"]),
    ("k", &["看", "可", "开", "快", "口"]),
    ("l", &["了", "来", "里", "路", "老"]),
    ("m", &["吗", "没", "们", "面", "明"]),
    ("n", &["你", "那", "能", "年", "内"]),
    ("o", &["哦", "欧", "偶", "噢", "鸥"]),
    ("p", &["怕", "跑", "片", "平", "排"]),
    ("q", &["去", "起", "前", "请", "全"]),
    ("r", &["人", "让", "然", "日", "如"]),
    ("s", &["是", "说", "上", "时", "生"]),
    ("t", &["他", "她", "太", "天", "听"]),
    ("w", &["我", "为", "问", "无", "外"]),
    ("x", &["想", "下", "小", "先", "现"]),
    ("y", &["一", "有", "也", "要", "以"]),
    ("z", &["在", "这", "中", "做", "最"]),
];

/// Dynamically computes 5 authentic Sogou / macOS Pinyin candidates matching ONLY the
/// letters typed so far (`partial_py`), NEVER leaking later characters before their pinyin
/// initial has been typed (and dropping the target word on typos until corrected).
///
/// Backed by the GB2312-tiered frequency-ranked character table and 32k-word fast prefix index
/// so both single-syllable (`ba` -> 把/吧/八/罢/巴) and multi-syllable bursts (`jian'k` -> 监控/健康/...)
/// display natural real-world Chinese IME candidates.
pub fn candidates_for_partial_pinyin(
    partial_py: &str,
    target_phrase: &str,
    target_pinyin: &str,
) -> Vec<String> {
    let lex = lexicon();
    let mut cands: Vec<String> = Vec::with_capacity(5);
    let push_uniq = |cands: &mut Vec<String>, s: String| {
        if cands.len() < 5 && !s.is_empty() && !cands.iter().any(|c| c == &s) {
            cands.push(s);
        }
    };

    let typed_syls: Vec<&str> = partial_py.split('\'').filter(|s| !s.is_empty()).collect();
    if typed_syls.is_empty() {
        return vec![
            "的".into(),
            "是".into(),
            "在".into(),
            "了".into(),
            "一".into(),
        ];
    }
    let target_syls: Vec<&str> = target_pinyin
        .split('\'')
        .filter(|s| !s.is_empty())
        .collect();
    let target_chars: Vec<char> = target_phrase.chars().collect();
    let k = typed_syls.len();

    // Check if every typed syllable matches the corresponding target syllable prefix
    let matches_target_prefix = k <= target_syls.len()
        && typed_syls.iter().enumerate().all(|(i, ts)| {
            if i + 1 < k {
                *ts == target_syls[i]
            } else {
                target_syls[i].starts_with(ts)
            }
        });

    if k == 1 {
        let s0 = typed_syls[0];
        if s0.len() == 1 {
            // Single initial letter (e.g. "b", "z", "c"): realistic high-frequency single chars only
            // If target is a 1-letter complete syllable (e.g. "a", "e", "o"), keep target #1 so ImeCommit(1) is exact.
            if matches_target_prefix && target_syls.len() == 1 && s0 == target_syls[0] {
                if let Some(&c0) = target_chars.first() {
                    push_uniq(&mut cands, c0.to_string());
                }
            }
            if let Some((_, list)) = INITIAL_COMMON_CHARS.iter().find(|&&(k0, _)| k0 == s0) {
                for &ch in *list {
                    push_uniq(&mut cands, ch.to_string());
                }
            }
        } else {
            // Multi-letter 1st syllable (e.g. "ba", "ban", "bang", "be", "bei")
            if matches_target_prefix && !target_syls.is_empty() && s0 == target_syls[0] {
                if let Some(&c0) = target_chars.first() {
                    push_uniq(&mut cands, c0.to_string());
                }
            }
            // 1. Frequency-ranked exact syllable homophones (e.g. "ba" -> 把/吧/八/罢/巴)
            if let Some(exact) = lex.py_to_chars.get(s0) {
                for &ch in exact {
                    push_uniq(&mut cands, ch.to_string());
                    if cands.len() >= 5 {
                        break;
                    }
                }
            }
            // 2. Prefix-matching syllables (e.g. "be" -> bei/ben, "zh" -> zhe/zhi/zhong)
            if cands.len() < 5 {
                if matches_target_prefix && s0.len() >= 2 {
                    if let Some(&c0) = target_chars.first() {
                        push_uniq(&mut cands, c0.to_string());
                    }
                }
                let mut matching_syls: Vec<(&str, u32)> = lex
                    .py_to_chars
                    .iter()
                    .filter(|(&py, _)| py.starts_with(s0) && py != s0)
                    .map(|(&py, chars)| {
                        let top_freq = chars
                            .first()
                            .and_then(|c| lex.char_freq.get(c).copied())
                            .unwrap_or(1);
                        (py, top_freq)
                    })
                    .collect();
                matching_syls.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
                for (py, _) in matching_syls {
                    if let Some(chars) = lex.py_to_chars.get(py) {
                        for &ch in chars.iter().take(2) {
                            push_uniq(&mut cands, ch.to_string());
                            if cands.len() >= 5 {
                                break;
                            }
                        }
                    }
                    if cands.len() >= 5 {
                        break;
                    }
                }
            }
        }
    } else {
        // Multi-syllable pre-edit (k >= 2, e.g. "bei'z", "bang'wo'cha", "zhan'tai'fu'yuan'tu", or typo "jian'konf")
        if matches_target_prefix {
            let take_n = k.min(target_chars.len());
            let head: String = target_chars.iter().take(take_n).collect();
            push_uniq(&mut cands, head);
        }

        let s0 = typed_syls[0];
        let max_alt_words = if k >= 4 { 2 } else { 3 };

        // 1. High-frequency dictionary words matching ALL k typed syllables (exact or prefix on last syllable)
        if let Some(exact_words) = lex.py_to_words.get(partial_py) {
            for &w in exact_words {
                if cands.len() >= 1 + max_alt_words {
                    break;
                }
                push_uniq(&mut cands, w.to_string());
            }
        }
        if cands.len() < 1 + max_alt_words {
            if let Some(bucket) = lex.words_by_first_syl.get(s0) {
                for iw in bucket {
                    if cands.len() >= 1 + max_alt_words {
                        break;
                    }
                    if iw.syl_count as usize != k {
                        continue;
                    }
                    if matches_pinyin_prefix(&iw.py, &typed_syls) {
                        push_uniq(&mut cands, iw.word.to_string());
                    }
                }
            }
        }

        // 2. For longer multi-word bursts (k >= 3), surface real leading lexical words
        //    (e.g. while typing "站台复原图", show "站台" as #2 — NEVER broken non-words like "站台复原"!)
        if matches_target_prefix && k >= 3 {
            let max_prefix = (k - 1).min(target_chars.len());
            for len in (2..=max_prefix).rev() {
                if cands.len() >= 3 {
                    break;
                }
                let sub: String = target_chars.iter().take(len).collect();
                if lex.words.contains_key(sub.as_str()) {
                    push_uniq(&mut cands, sub);
                }
            }
        }

        // 3. Leading 2-syllable dictionary words matching typed_syls[0..2] when k >= 3
        if k >= 3 && cands.len() < 3 {
            let first_two = format!("{}'{}", typed_syls[0], typed_syls[1]);
            if let Some(words2) = lex.py_to_words.get(&first_two) {
                for &w in words2.iter().take(2) {
                    push_uniq(&mut cands, w.to_string());
                }
            }
        }

        // 4. First character of target if first syllable matches, then frequency-ranked 1st-syllable homophones
        if !target_chars.is_empty() && s0 == target_syls.first().copied().unwrap_or("") {
            push_uniq(&mut cands, target_chars[0].to_string());
        }
        if let Some(exact) = lex.py_to_chars.get(s0) {
            for &ch in exact {
                push_uniq(&mut cands, ch.to_string());
                if cands.len() >= 5 {
                    break;
                }
            }
        }
    }

    // Final deterministic fallback if a rare prefix/typo still has < 5 candidates
    if cands.len() < 5 {
        let first_ch = typed_syls[0].chars().next().unwrap_or('a').to_string();
        if let Some((_, list)) = INITIAL_COMMON_CHARS
            .iter()
            .find(|&&(k0, _)| k0 == first_ch.as_str())
        {
            for &ch in *list {
                push_uniq(&mut cands, ch.to_string());
            }
        }
    }
    for fallback in ["的", "是", "在", "了", "一"] {
        push_uniq(&mut cands, fallback.to_string());
    }

    cands
}

fn matches_pinyin_prefix(word_py: &str, typed_syls: &[&str]) -> bool {
    let mut iter = word_py.split('\'');
    let k = typed_syls.len();
    for (idx, &ts) in typed_syls.iter().enumerate() {
        let Some(ws) = iter.next() else {
            return false;
        };
        if idx + 1 < k {
            if ws != ts {
                return false;
            }
        } else if !ws.starts_with(ts) {
            return false;
        }
    }
    iter.next().is_none()
}

/// Splits a syllable-delimited pinyin string like `"bei'zhan"` into individual keystroke tokens
/// (`"b"`, `"e"`, `"i"`, `"'z"`, `"h"`, `"a"`, `"n"`) so syllable apostrophes attach automatically
/// to the following letter with zero extra fake keystrokes.
fn split_pinyin_keystrokes(pinyin: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut iter = pinyin.grapheme_indices(true).peekable();
    while let Some((start, g)) = iter.next() {
        if g == "'" {
            if let Some(&(next_start, next_g)) = iter.peek() {
                iter.next();
                tokens.push(pinyin[start..next_start + next_g.len()].to_string());
                continue;
            }
        }
        tokens.push(g.to_string());
    }
    tokens
}

/// Build frame-accurate `InputEditOp` sequence using the built-in Chinese tokenizer + Pinyin lexicon
/// so EVERY Chinese typing event deterministically types natural semantic phrases with live IME candidates.
pub fn build_auto_ime_ops(
    text: &str,
    explicit_pinyin: Option<&str>,
    explicit_choices: &[String],
    hesitate_delete: Option<&str>,
    typo_word: Option<&str>,
    send: bool,
    explicit_duration: Option<f32>,
) -> (Vec<InputEditOp>, f32) {
    let mut ops = Vec::new();
    let mut t = 0.08f32;
    let total_chars = text.chars().count().max(1);
    // Keep long sentences snappy yet clearly readable so IME popup is always visible on screen
    let letter_step = if total_chars > 24 {
        0.052f32
    } else if total_chars > 14 {
        0.062f32
    } else {
        0.075f32
    };
    // Natural cognitive pause between semantic bursts (slightly longer after committing a fluent phrase)
    let commit_pause = if total_chars > 20 { 0.13f32 } else { 0.16f32 };

    let cleaned_explicit: Vec<String> = explicit_choices
        .iter()
        .map(|s| strip_choice_num(s))
        .filter(|s| !s.is_empty())
        .take(9)
        .collect();
    let matched_explicit = explicit_pinyin
        .filter(|p| !p.trim().is_empty())
        .and_then(|py| {
            cleaned_explicit.iter().enumerate().find_map(|(idx, word)| {
                text.find(word.as_str())
                    .map(|pos| (py, idx + 1, pos, word.len()))
            })
        });

    let push_segments = |slice: &str, ops: &mut Vec<InputEditOp>, t: &mut f32, allow_typo: bool| {
        for seg in segment_text_for_ime(slice) {
            match seg {
                ImeSegment::Literal(lit) => {
                    let n = lit.graphemes(true).count().max(1);
                    ops.push(InputEditOp {
                        at: *t,
                        kind: InputEditOpKind::Insert {
                            text: lit,
                            interval: 0.075,
                        },
                    });
                    *t += n as f32 * 0.075 + 0.08;
                }
                ImeSegment::Chinese {
                    text: phrase,
                    pinyin,
                    candidates: _,
                } => {
                    let tokens = split_pinyin_keystrokes(&pinyin);
                    let key_cnt = tokens.len().max(1);
                    let trigger_typo = allow_typo
                        && typo_word
                            .map(|tw| !tw.is_empty() && phrase.contains(tw))
                            .unwrap_or(false);
                    if trigger_typo && key_cnt >= 2 {
                        let right_last = tokens.last().cloned().unwrap_or_else(|| "a".into());
                        let wrong_char = if right_last == "g" { "f" } else { "e" };
                        let mut accum = String::new();
                        for tok in &tokens[..tokens.len() - 1] {
                            accum.push_str(tok);
                            let cands = candidates_for_partial_pinyin(&accum, &phrase, &pinyin);
                            ops.push(InputEditOp {
                                at: *t,
                                kind: InputEditOpKind::ImeType {
                                    pinyin: tok.clone(),
                                    choices: cands,
                                    interval: letter_step,
                                },
                            });
                            *t += letter_step;
                        }
                        // Wrong final keystroke: candidate list genuinely reacts to the typo!
                        let wrong_accum = format!("{accum}{wrong_char}");
                        let wrong_cands =
                            candidates_for_partial_pinyin(&wrong_accum, &phrase, &pinyin);
                        ops.push(InputEditOp {
                            at: *t,
                            kind: InputEditOpKind::ImeType {
                                pinyin: wrong_char.to_string(),
                                choices: wrong_cands,
                                interval: letter_step,
                            },
                        });
                        *t += letter_step + 0.16;
                        ops.push(InputEditOp {
                            at: *t,
                            kind: InputEditOpKind::Backspace {
                                count: 1,
                                interval: 0.08,
                            },
                        });
                        *t += 0.14;
                        accum.push_str(&right_last);
                        let fixed_cands = candidates_for_partial_pinyin(&accum, &phrase, &pinyin);
                        ops.push(InputEditOp {
                            at: *t,
                            kind: InputEditOpKind::ImeType {
                                pinyin: right_last,
                                choices: fixed_cands,
                                interval: letter_step,
                            },
                        });
                        *t += letter_step + 0.16;
                    } else {
                        let mut accum = String::new();
                        for tok in &tokens {
                            accum.push_str(tok);
                            let cands = candidates_for_partial_pinyin(&accum, &phrase, &pinyin);
                            ops.push(InputEditOp {
                                at: *t,
                                kind: InputEditOpKind::ImeType {
                                    pinyin: tok.clone(),
                                    choices: cands,
                                    interval: letter_step,
                                },
                            });
                            *t += letter_step;
                        }
                        *t += 0.14;
                    }
                    ops.push(InputEditOp {
                        at: *t,
                        kind: InputEditOpKind::ImeCommit { choice: 1 },
                    });
                    *t += commit_pause;
                }
            }
        }
    };

    // Optional hesitate-delete emotional beat: routed through real Pinyin IME so Chinese never pops in raw!
    if let Some(draft) = hesitate_delete.filter(|d| !d.trim().is_empty()) {
        let n = draft.graphemes(true).count().max(1);
        push_segments(draft, &mut ops, &mut t, false);
        t += 0.24;
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Backspace {
                count: n,
                interval: 0.052,
            },
        });
        t += n as f32 * 0.052 + 0.18;
    }

    if let Some((exp_py, exp_choice, pos, word_len)) = matched_explicit {
        let (prefix, suffix) = (&text[..pos], &text[pos + word_len..]);
        if !prefix.is_empty() {
            push_segments(prefix, &mut ops, &mut t, true);
        }
        let py_n = exp_py.graphemes(true).filter(|g| *g != "'").count().max(1);
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::ImeType {
                pinyin: exp_py.to_owned(),
                choices: cleaned_explicit,
                interval: letter_step,
            },
        });
        t += py_n as f32 * letter_step + 0.16;
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::ImeCommit { choice: exp_choice },
        });
        t += commit_pause;
        if !suffix.is_empty() {
            push_segments(suffix, &mut ops, &mut t, true);
        }
    } else {
        push_segments(text, &mut ops, &mut t, true);
    }

    if send {
        ops.push(InputEditOp {
            at: t,
            kind: InputEditOpKind::Send,
        });
        t += 0.48;
    } else {
        t += 0.24;
    }

    let min_dur = (t + 0.08).max(0.9);
    let total_dur = explicit_duration.map_or(min_dur, |d| d.max(min_dur));
    (ops, total_dur)
}

fn strip_choice_num(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix(|c: char| c.is_ascii_digit()) {
        if let Some(word) = rest.strip_prefix('.').or_else(|| rest.strip_prefix('、')) {
            let word = word.trim();
            if !word.is_empty() {
                return word.to_owned();
            }
        }
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_common_hanzi_and_polyphone_phrases() {
        assert_eq!(lookup_char_pinyin('搜'), Some("sou"));
        assert_eq!(lookup_char_pinyin('狗'), Some("gou"));
        assert_eq!(lookup_phrase_pinyin("银行").as_deref(), Some("yin'hang"));
        assert_eq!(lookup_phrase_pinyin("音乐").as_deref(), Some("yin'yue"));
        assert_eq!(lookup_phrase_pinyin("重新").as_deref(), Some("chong'xin"));
        assert_eq!(
            lookup_phrase_pinyin("复原图").as_deref(),
            Some("fu'yuan'tu")
        );
    }

    #[test]
    fn auto_segments_mixed_sentence_and_always_emits_ime_ops() {
        let segs = segment_text_for_ime("帮我查2008年北站照片！");
        assert!(segs.iter().any(|s| matches!(
            s,
            ImeSegment::Chinese { text, pinyin, candidates }
            if text == "帮我查" && pinyin == "bang'wo'cha" && candidates.len() == 5
        )));
        assert!(segs
            .iter()
            .any(|s| matches!(s, ImeSegment::Literal(l) if l == "2008")));

        let (ops, dur) =
            build_auto_ime_ops("帮我生成一张夜景图片", None, &[], None, None, true, None);
        assert!(dur > 1.0);
        let ime_types = ops
            .iter()
            .filter(|o| matches!(o.kind, InputEditOpKind::ImeType { .. }))
            .count();
        let ime_commits = ops
            .iter()
            .filter(|o| matches!(o.kind, InputEditOpKind::ImeCommit { .. }))
            .count();
        assert!(
            (2..=3).contains(&ime_commits),
            "expected 2-3 semantic phrase commits for 10-char sentence, got {ime_commits}"
        );
        assert!(
            ime_types > ime_commits,
            "progressive per-keystroke IME must emit dynamic choices per letter"
        );
        assert!(matches!(ops.last().unwrap().kind, InputEditOpKind::Send));
    }

    #[test]
    fn partial_pinyin_never_leaks_untyped_characters_and_reacts_to_typos() {
        // Typing "b" / "be" / "bei" for "北站" must ONLY show 1-char candidates until "'z" is typed
        let c_b = candidates_for_partial_pinyin("b", "北站", "bei'zhan");
        assert_eq!(c_b.len(), 5);
        assert!(
            !c_b.iter().any(|c| c == "北站"),
            "b must not leak 北站: {c_b:?}"
        );
        assert_eq!(c_b[0], "不");

        let c_be = candidates_for_partial_pinyin("be", "北站", "bei'zhan");
        assert!(
            !c_be.iter().any(|c| c == "北站"),
            "be must not leak 北站: {c_be:?}"
        );

        let c_bei = candidates_for_partial_pinyin("bei", "北站", "bei'zhan");
        assert_eq!(c_bei[0], "北");
        assert!(
            !c_bei.iter().any(|c| c == "北站"),
            "bei must not leak 北站: {c_bei:?}"
        );

        let c_beiz = candidates_for_partial_pinyin("bei'z", "北站", "bei'zhan");
        assert_eq!(c_beiz[0], "北站");

        // Frequency-ranked single-syllable candidates: "ba" -> 把/吧, "ban" -> 办/半
        let c_ba = candidates_for_partial_pinyin("ba", "帮我查一下", "bang'wo'cha'yi'xia");
        assert_eq!(c_ba[0], "把");
        assert_eq!(c_ba[1], "吧");
        let c_ban = candidates_for_partial_pinyin("ban", "帮我查一下", "bang'wo'cha'yi'xia");
        assert_eq!(c_ban[0], "办");
        assert_eq!(c_ban[1], "半");

        // Multi-word burst prefix matching: typing "zhan'tai'fu" shows "站台复" #1 and real word "站台" #2
        let c_ztf =
            candidates_for_partial_pinyin("zhan'tai'fu", "站台复原图", "zhan'tai'fu'yuan'tu");
        assert_eq!(c_ztf[0], "站台复");
        assert_eq!(c_ztf[1], "站台");
        assert!(!c_ztf.iter().any(|c| c.contains('原') || c.contains('图')));

        // Typo "jian'konf" must drop "监控" from #1 until corrected to "jian'kong"
        let c_jk = candidates_for_partial_pinyin("jian'k", "监控", "jian'kong");
        assert_eq!(c_jk[0], "监控");
        assert!(
            c_jk.iter().any(|c| c == "健康"),
            "expected high-frequency dictionary neighbor 健康 for jian'k: {c_jk:?}"
        );
        let c_typo = candidates_for_partial_pinyin("jian'konf", "监控", "jian'kong");
        assert_ne!(
            c_typo[0], "监控",
            "typo must not keep 监控 at #1: {c_typo:?}"
        );
        let c_fixed = candidates_for_partial_pinyin("jian'kong", "监控", "jian'kong");
        assert_eq!(c_fixed[0], "监控");
    }
}
