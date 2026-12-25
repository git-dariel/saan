use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::domain::models::{ItemKind, LibraryItem};

pub const MAX_QUERY_CHARS: usize = 256;
pub const MAX_QUERY_TOKENS: usize = 12;
pub const MAX_QUOTED_PHRASES: usize = 4;
pub const MAX_SYNONYMS_PER_TOKEN: usize = 3;
pub const DEFAULT_SEARCH_LIMIT: u32 = 30;
pub const MAX_SEARCH_LIMIT: u32 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DateRangeFilter {
    #[default]
    All,
    #[serde(rename = "7d")]
    Last7Days,
    #[serde(rename = "30d")]
    Last30Days,
    #[serde(rename = "1y")]
    Last1Year,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchFilters {
    pub kind: Option<ItemKind>,
    pub category_id: Option<String>,
    pub date_range: Option<DateRangeFilter>,
    pub max_amount: Option<f64>,
    pub min_amount: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchItemsRequest {
    pub text: String,
    #[serde(default)]
    pub filters: SearchFilters,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResultItem {
    pub item: LibraryItem,
    pub snippet: String,
    pub match_reasons: Vec<String>,
    pub score: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResponse {
    pub results: Vec<SearchResultItem>,
    pub total_count: u64,
    pub has_more: bool,
    pub limit: u32,
    pub offset: u32,
    pub guidance: Option<String>,
    pub elapsed_ms: f64,
}

#[derive(Debug, Clone)]
pub struct TokenGroup {
    pub original: String,
    pub synonyms: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedQuery {
    pub phrases: Vec<String>,
    pub token_groups: Vec<TokenGroup>,
    pub inferred_max_amount: Option<f64>,
    pub inferred_min_amount: Option<f64>,
    pub guidance: Option<String>,
}

impl ParsedQuery {
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty() && self.token_groups.is_empty()
    }

    pub fn all_primary_terms(&self) -> Vec<String> {
        let mut terms = Vec::new();
        for p in &self.phrases {
            terms.push(p.clone());
        }
        for tg in &self.token_groups {
            terms.push(tg.original.clone());
        }
        terms
    }

    pub fn all_expanded_terms(&self) -> Vec<String> {
        let mut terms = self.all_primary_terms();
        for tg in &self.token_groups {
            for s in &tg.synonyms {
                terms.push(s.clone());
            }
        }
        terms
    }
}

/// Curated, small, deterministic English/Filipino/Taglish synonym groups.
/// Bounded to prevent combinatorial query explosion.
const SYNONYM_GROUPS: &[&[&str]] = &[
    &["receipt", "resibo", "invoice"],
    &["apartment", "condo", "rent", "upa", "lease"],
    &["warranty", "guarantee"],
    &["resume", "cv"],
    &["notes", "reviewer", "study"],
    &["bill", "singil", "statement", "bayad"],
    &["deposit", "downpayment"],
];

/// Normalizes text for deterministic matching: NFKD decomposition, strips combining
/// diacritics (e.g., `Café Niño` -> `cafe nino`), lowercases, and folds punctuation.
pub fn normalize_for_matching(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut last_was_space = true;

    for ch in input.nfkd() {
        if is_combining_mark(ch) {
            continue;
        }
        for lower in ch.to_lowercase() {
            if lower.is_alphanumeric() {
                out.push(lower);
                last_was_space = false;
            } else if !last_was_space {
                out.push(' ');
                last_was_space = true;
            }
        }
    }

    out.trim().to_string()
}

fn is_combining_mark(ch: char) -> bool {
    let code = ch as u32;
    (0x0300..=0x036F).contains(&code)
        || (0x1AB0..=0x1AFF).contains(&code)
        || (0x1DC0..=0x1DFF).contains(&code)
        || (0x20D0..=0x20FF).contains(&code)
        || (0xFE20..=0xFE2F).contains(&code)
}

pub fn synonyms_for(token: &str) -> Vec<String> {
    let mut out = Vec::new();
    for group in SYNONYM_GROUPS {
        if group.contains(&token) {
            for &word in *group {
                if word != token && !out.iter().any(|w| w == word) {
                    out.push(word.to_string());
                    if out.len() >= MAX_SYNONYMS_PER_TOKEN {
                        return out;
                    }
                }
            }
        }
    }
    out
}

/// Parses a user query safely into bounded quoted phrases, normalized token groups,
/// explicit numeric bounds (`below 15000`), and honest guidance for subjective words (`cheap`).
pub fn parse_search_query(raw: &str) -> ParsedQuery {
    let sanitized: String = raw
        .chars()
        .filter(|c| !c.is_control() || *c == ' ' || *c == '\t')
        .take(MAX_QUERY_CHARS)
        .collect();

    let mut phrases = Vec::new();
    let mut unquoted = String::new();
    let mut in_quotes = false;
    let mut current_phrase = String::new();

    for ch in sanitized.chars() {
        if ch == '"' {
            if in_quotes {
                let norm = normalize_for_matching(&current_phrase);
                if !norm.is_empty() && phrases.len() < MAX_QUOTED_PHRASES {
                    phrases.push(norm);
                }
                current_phrase.clear();
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            current_phrase.push(ch);
        } else {
            unquoted.push(ch);
        }
    }
    // Unclosed quote: treat trailing text as ordinary keywords rather than failing.
    if !current_phrase.is_empty() {
        unquoted.push(' ');
        unquoted.push_str(&current_phrase);
    }

    let raw_words: Vec<String> = normalize_for_matching(&unquoted)
        .split_whitespace()
        .map(String::from)
        .collect();

    let mut inferred_max_amount: Option<f64> = None;
    let mut inferred_min_amount: Option<f64> = None;
    let mut guidance: Option<String> = None;
    let mut kept_tokens: Vec<String> = Vec::new();
    let mut seen_tokens: HashSet<String> = HashSet::new();

    let mut i = 0;
    while i < raw_words.len() {
        let word = &raw_words[i];

        if word == "cheap" || word == "mura" || word == "affordable" {
            guidance = Some(
                "Note: subjective terms like 'cheap' have no fixed meaning. Try an explicit amount filter such as 'below 15000'."
                    .to_string(),
            );
            i += 1;
            continue;
        }

        if (word == "below" || word == "under") && i + 1 < raw_words.len() {
            if let Ok(val) = raw_words[i + 1].parse::<f64>() {
                if val.is_finite() && val >= 0.0 {
                    inferred_max_amount = Some(val);
                    i += 2;
                    continue;
                }
            }
        }

        if (word == "above" || word == "over") && i + 1 < raw_words.len() {
            if let Ok(val) = raw_words[i + 1].parse::<f64>() {
                if val.is_finite() && val >= 0.0 {
                    inferred_min_amount = Some(val);
                    i += 2;
                    continue;
                }
            }
        }

        if seen_tokens.insert(word.clone()) && kept_tokens.len() < MAX_QUERY_TOKENS {
            kept_tokens.push(word.clone());
        }
        i += 1;
    }

    let token_groups = kept_tokens
        .into_iter()
        .map(|original| {
            let synonyms = synonyms_for(&original);
            TokenGroup { original, synonyms }
        })
        .collect();

    ParsedQuery {
        phrases,
        token_groups,
        inferred_max_amount,
        inferred_min_amount,
        guidance,
    }
}

fn fts_quote_term(term: &str, prefix: bool) -> String {
    let escaped = term.replace('"', "\"\"");
    if prefix && term.chars().count() >= 3 {
        format!("\"{escaped}\"*")
    } else {
        format!("\"{escaped}\"")
    }
}

/// Builds a strictly escaped FTS5 MATCH expression with zero raw operator injection.
/// `require_all_groups = true` joins groups with AND; `false` joins with OR for recall fallback.
pub fn build_safe_fts5_match(parsed: &ParsedQuery, require_all_groups: bool) -> Option<String> {
    let mut parts = Vec::new();

    for phrase in &parsed.phrases {
        if !phrase.is_empty() {
            parts.push(fts_quote_term(phrase, false));
        }
    }

    for group in &parsed.token_groups {
        if group.synonyms.is_empty() {
            parts.push(fts_quote_term(&group.original, true));
        } else {
            let mut alts = Vec::with_capacity(1 + group.synonyms.len());
            alts.push(fts_quote_term(&group.original, true));
            for syn in &group.synonyms {
                alts.push(fts_quote_term(syn, true));
            }
            parts.push(format!("({})", alts.join(" OR ")));
        }
    }

    if parts.is_empty() {
        return None;
    }

    let joiner = if require_all_groups { " AND " } else { " OR " };
    Some(parts.join(joiner))
}

/// Bounded Levenshtein edit distance with early exit once every row entry exceeds `max_dist`.
pub fn bounded_levenshtein(a: &str, b: &str, max_dist: usize) -> Option<usize> {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let n = a_chars.len();
    let m = b_chars.len();

    if n.abs_diff(m) > max_dist {
        return None;
    }
    if n == 0 {
        return (m <= max_dist).then_some(m);
    }
    if m == 0 {
        return (n <= max_dist).then_some(n);
    }

    let mut prev: Vec<usize> = (0..=m).collect();
    let mut curr = vec![0usize; m + 1];

    for i in 1..=n {
        curr[0] = i;
        let mut row_min = curr[0];
        for j in 1..=m {
            let cost = usize::from(a_chars[i - 1] != b_chars[j - 1]);
            let val = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            curr[j] = val;
            if val < row_min {
                row_min = val;
            }
        }
        if row_min > max_dist {
            return None;
        }
        std::mem::swap(&mut prev, &mut curr);
    }

    let dist = prev[m];
    (dist <= max_dist).then_some(dist)
}

/// Parses an explicit literal currency string (e.g. `"PHP 14,500.00"`, `"₱480"`, `"$99.50"`)
/// into a positive numeric value. Returns `None` if unparseable.
pub fn parse_currency_value(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    if cleaned.is_empty() {
        return None;
    }
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Produces a safe plain-text snippet around the earliest matching term.
/// Never emits HTML markup.
pub fn build_safe_snippet(text: &str, match_terms: &[String]) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "No extracted text available. Searchable by title and filename.".to_string();
    }

    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 160 {
        return trimmed.to_string();
    }

    let lower_text = trimmed.to_lowercase();
    let mut best_char_idx: Option<usize> = None;

    for term in match_terms {
        if term.is_empty() {
            continue;
        }
        if let Some(byte_idx) = lower_text.find(&term.to_lowercase()) {
            let char_idx = lower_text[..byte_idx].chars().count();
            if best_char_idx.is_none_or(|cur| char_idx < cur) {
                best_char_idx = Some(char_idx);
            }
        }
    }

    let start = best_char_idx.map(|i| i.saturating_sub(45)).unwrap_or(0);
    let end = (start + 160).min(chars.len());
    let slice: String = chars[start..end].iter().collect();
    let prefix = if start > 0 { "…" } else { "" };
    let suffix = if end < chars.len() { "…" } else { "" };
    format!("{prefix}{}{suffix}", slice.trim())
}
