use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::domain::models::ItemKind;

pub const CLASSIFICATION_RULES_VERSION: i64 = 1;
const CATEGORY_THRESHOLD: i32 = 4;
const CATEGORY_MIN_MARGIN: i32 = 2;
const MAX_SUGGESTED_TAGS: usize = 6;
const MAX_EXTRACTED_FIELDS: usize = 30;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedField {
    pub field: String,
    pub value: String,
    pub source_range: Option<String>,
    pub rule_id: String,
    pub user_confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassificationOutcome {
    pub category_id: String,
    pub rule_id: String,
    pub suggested_tags: Vec<String>,
    pub extracted_fields: Vec<ExtractedField>,
    pub rules_version: i64,
}

struct KeywordRule {
    category: &'static str,
    phrase: &'static str,
    weight: i32,
    tag: Option<&'static str>,
}

/// Versioned deterministic keyword & Taglish/English classification rules.
/// Single ambiguous words carry low weight so a category is chosen only when
/// total evidence meets threshold and margin above the runner-up.
const KEYWORD_RULES: &[KeywordRule] = &[
    // Receipts & Warranty (English + Filipino/Taglish)
    KeywordRule {
        category: "receipts",
        phrase: "official receipt",
        weight: 4,
        tag: Some("receipt"),
    },
    KeywordRule {
        category: "receipts",
        phrase: "receipt",
        weight: 3,
        tag: Some("receipt"),
    },
    KeywordRule {
        category: "receipts",
        phrase: "resibo",
        weight: 4,
        tag: Some("receipt"),
    },
    KeywordRule {
        category: "receipts",
        phrase: "invoice",
        weight: 3,
        tag: Some("invoice"),
    },
    KeywordRule {
        category: "receipts",
        phrase: "warranty",
        weight: 3,
        tag: Some("warranty"),
    },
    KeywordRule {
        category: "receipts",
        phrase: "subtotal",
        weight: 2,
        tag: None,
    },
    KeywordRule {
        category: "receipts",
        phrase: "amount due",
        weight: 2,
        tag: None,
    },
    KeywordRule {
        category: "receipts",
        phrase: "total",
        weight: 1,
        tag: None,
    },
    KeywordRule {
        category: "receipts",
        phrase: "vat",
        weight: 2,
        tag: None,
    },
    KeywordRule {
        category: "receipts",
        phrase: "bayad",
        weight: 2,
        tag: None,
    },
    KeywordRule {
        category: "receipts",
        phrase: "sukli",
        weight: 3,
        tag: Some("receipt"),
    },
    // Housing & Listings
    KeywordRule {
        category: "housing",
        phrase: "apartment",
        weight: 3,
        tag: Some("apartment"),
    },
    KeywordRule {
        category: "housing",
        phrase: "condo",
        weight: 3,
        tag: Some("condo"),
    },
    KeywordRule {
        category: "housing",
        phrase: "condominium",
        weight: 3,
        tag: Some("condo"),
    },
    KeywordRule {
        category: "housing",
        phrase: "monthly rent",
        weight: 4,
        tag: Some("rent"),
    },
    KeywordRule {
        category: "housing",
        phrase: "rent",
        weight: 2,
        tag: Some("rent"),
    },
    KeywordRule {
        category: "housing",
        phrase: "upa",
        weight: 3,
        tag: Some("rent"),
    },
    KeywordRule {
        category: "housing",
        phrase: "security deposit",
        weight: 3,
        tag: Some("lease"),
    },
    KeywordRule {
        category: "housing",
        phrase: "deposit",
        weight: 1,
        tag: None,
    },
    KeywordRule {
        category: "housing",
        phrase: "lease",
        weight: 3,
        tag: Some("lease"),
    },
    KeywordRule {
        category: "housing",
        phrase: "landlord",
        weight: 3,
        tag: Some("housing"),
    },
    KeywordRule {
        category: "housing",
        phrase: "tenant",
        weight: 2,
        tag: Some("housing"),
    },
    KeywordRule {
        category: "housing",
        phrase: "studio",
        weight: 1,
        tag: None,
    },
    KeywordRule {
        category: "housing",
        phrase: "viewing",
        weight: 1,
        tag: None,
    },
    // Study & Reference
    KeywordRule {
        category: "study",
        phrase: "subnet",
        weight: 3,
        tag: Some("networking"),
    },
    KeywordRule {
        category: "study",
        phrase: "cidr",
        weight: 3,
        tag: Some("networking"),
    },
    KeywordRule {
        category: "study",
        phrase: "syllabus",
        weight: 3,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "lecture",
        weight: 3,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "homework",
        weight: 3,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "exam",
        weight: 2,
        tag: Some("exam"),
    },
    KeywordRule {
        category: "study",
        phrase: "quiz",
        weight: 2,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "study notes",
        weight: 4,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "reviewer",
        weight: 3,
        tag: Some("study"),
    },
    KeywordRule {
        category: "study",
        phrase: "chapter",
        weight: 1,
        tag: None,
    },
    KeywordRule {
        category: "study",
        phrase: "algorithm",
        weight: 2,
        tag: Some("study"),
    },
    // Documents
    KeywordRule {
        category: "documents",
        phrase: "resume",
        weight: 4,
        tag: Some("resume"),
    },
    KeywordRule {
        category: "documents",
        phrase: "curriculum vitae",
        weight: 4,
        tag: Some("resume"),
    },
    KeywordRule {
        category: "documents",
        phrase: "certificate",
        weight: 3,
        tag: Some("certificate"),
    },
    KeywordRule {
        category: "documents",
        phrase: "employment",
        weight: 2,
        tag: Some("career"),
    },
    KeywordRule {
        category: "documents",
        phrase: "contract",
        weight: 3,
        tag: Some("contract"),
    },
    KeywordRule {
        category: "documents",
        phrase: "agreement",
        weight: 2,
        tag: Some("contract"),
    },
    KeywordRule {
        category: "documents",
        phrase: "statement",
        weight: 2,
        tag: Some("statement"),
    },
    KeywordRule {
        category: "documents",
        phrase: "policy",
        weight: 2,
        tag: Some("policy"),
    },
];

fn contains_phrase(haystack: &str, phrase: &str) -> bool {
    if phrase.contains(' ') {
        return haystack.contains(phrase);
    }
    haystack
        .split(|c: char| !c.is_alphanumeric())
        .any(|token| token == phrase)
}

pub fn classify_and_extract(
    kind: ItemKind,
    display_title: &str,
    original_name: &str,
    extracted_text: &str,
) -> ClassificationOutcome {
    let extracted_fields = extract_literal_fields(extracted_text);

    let combined = format!(
        "{} {} {}",
        display_title.to_lowercase(),
        original_name.to_lowercase(),
        extracted_text.to_lowercase()
    );

    let mut scores: HashMap<&'static str, i32> = HashMap::new();
    let mut tags_ordered: Vec<String> = Vec::new();
    let mut seen_tags: HashSet<String> = HashSet::new();

    for rule in KEYWORD_RULES {
        if contains_phrase(&combined, rule.phrase) {
            *scores.entry(rule.category).or_insert(0) += rule.weight;
            if let Some(tag) = rule.tag {
                if seen_tags.insert(tag.to_string()) && tags_ordered.len() < MAX_SUGGESTED_TAGS {
                    tags_ordered.push(tag.to_string());
                }
            }
        }
    }

    // Mild structural boosters: explicit currency boosts receipts when receipt clues already exist.
    if extracted_fields
        .iter()
        .any(|f| f.field == "currency_amount")
    {
        if let Some(score) = scores.get_mut("receipts") {
            *score += 1;
        }
    }

    // Mild format prior for DOCX/PDF documents only when document clues already exist.
    if matches!(kind, ItemKind::Docx | ItemKind::Pdf) {
        if let Some(score) = scores.get_mut("documents") {
            *score += 1;
        }
    }

    let mut ranked: Vec<(&'static str, i32)> = scores.into_iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let (category_id, rule_id) = match ranked.as_slice() {
        [(top_cat, top_score)] if *top_score >= CATEGORY_THRESHOLD => (
            (*top_cat).to_string(),
            format!("rule_cat_{top_cat}_v{CLASSIFICATION_RULES_VERSION}"),
        ),
        [(top_cat, top_score), (_, second_score), ..]
            if *top_score >= CATEGORY_THRESHOLD
                && (*top_score - *second_score) >= CATEGORY_MIN_MARGIN =>
        {
            (
                (*top_cat).to_string(),
                format!("rule_cat_{top_cat}_v{CLASSIFICATION_RULES_VERSION}"),
            )
        }
        _ => match kind {
            ItemKind::Note => (
                "notes".to_string(),
                format!("rule_kind_note_v{CLASSIFICATION_RULES_VERSION}"),
            ),
            ItemKind::Url => (
                "links".to_string(),
                format!("rule_kind_url_v{CLASSIFICATION_RULES_VERSION}"),
            ),
            _ => (
                "uncategorized".to_string(),
                format!("rule_fallback_uncategorized_v{CLASSIFICATION_RULES_VERSION}"),
            ),
        },
    };

    ClassificationOutcome {
        category_id,
        rule_id,
        suggested_tags: tags_ordered,
        extracted_fields,
        rules_version: CLASSIFICATION_RULES_VERSION,
    }
}

fn email_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b[A-Za-z0-9._%+-]{1,64}@[A-Za-z0-9.-]{1,128}\.[A-Za-z]{2,12}\b")
            .expect("valid email regex")
    })
}

fn phone_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?x)
            \b(?:\+63[\s-]?9\d{2}[\s-]?\d{3}[\s-]?\d{4}
            |09\d{2}[\s-]?\d{3}[\s-]?\d{4}
            |\(\d{3}\)[\s-]?\d{3}[\s-]?\d{4})\b",
        )
        .expect("valid phone regex")
    })
}

fn currency_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:\b(?:PHP|USD|EUR|GBP|SGD)\s*|₱|\$)\d{1,3}(?:,\d{3})*(?:\.\d{2})?\b")
            .expect("valid currency regex")
    })
}

fn explicit_date_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?ix)
            \b(?:
                (?:19|20)\d{2}-(?:0[1-9]|1[0-2])-(?:0[1-9]|[12]\d|3[01])
                |(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Sept|Oct|Nov|Dec)[a-z]*\s+\d{1,2},\s+(?:19|20)\d{2}
                |\d{1,2}\s+(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Sept|Oct|Nov|Dec)[a-z]*\s+(?:19|20)\d{2}
            )\b",
        )
        .expect("valid explicit date regex")
    })
}

fn url_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\bhttps?://[^\s<>()\[\]{}\x22']{3,256}").expect("valid url regex")
    })
}

/// Extracts strictly literal, unambiguous fields with byte-offset provenance.
/// Ambiguous numeric dates (like `03/04/2026`) and bare numbers are intentionally ignored.
pub fn extract_literal_fields(text: &str) -> Vec<ExtractedField> {
    if text.trim().is_empty() {
        return Vec::new();
    }

    let mut fields = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();

    let patterns: &[(&str, &str, &Regex)] = &[
        ("email", "rule_field_email_v1", email_regex()),
        ("phone", "rule_field_phone_v1", phone_regex()),
        (
            "currency_amount",
            "rule_field_currency_v1",
            currency_regex(),
        ),
        ("explicit_date", "rule_field_date_v1", explicit_date_regex()),
        ("url", "rule_field_url_v1", url_regex()),
    ];

    for (field_name, rule_id, regex) in patterns {
        for m in regex.find_iter(text) {
            if fields.len() >= MAX_EXTRACTED_FIELDS {
                return fields;
            }
            let val = m.as_str().trim().trim_end_matches(['.', ',', ';']);
            if val.is_empty() {
                continue;
            }
            let key = ((*field_name).to_string(), val.to_string());
            if seen.insert(key) {
                fields.push(ExtractedField {
                    field: (*field_name).to_string(),
                    value: val.to_string(),
                    source_range: Some(format!("{}..{}", m.start(), m.end())),
                    rule_id: (*rule_id).to_string(),
                    user_confirmed: false,
                });
            }
        }
    }

    fields
}
