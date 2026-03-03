use once_cell::sync::Lazy;
use regex::Regex;

use crate::{RefcheckError, Result};

static DOI_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^10\.\d{4,9}/[-._;()/:A-Z0-9]+$").expect("DOI regex must compile")
});
static ARXIV_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(\d{4}\.\d{4,5}(v\d+)?)|([a-z\-]+(\.[a-z\-]+)?/\d{7}(v\d+)?)$")
        .expect("arXiv regex must compile")
});

pub fn sanitize_text(value: &str) -> String {
    collapse_whitespace(
        &value
            .chars()
            .filter(|c| !c.is_control())
            .collect::<String>(),
    )
}

pub fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn normalize_for_match(value: &str) -> String {
    let sanitized = sanitize_text(value).to_lowercase();
    let mut normalized = String::with_capacity(sanitized.len());
    for ch in sanitized.chars() {
        if ch.is_alphanumeric() || ch.is_whitespace() {
            normalized.push(ch);
        } else {
            normalized.push(' ');
        }
    }
    collapse_whitespace(&normalized)
}

pub fn normalize_doi(doi: &str) -> Result<String> {
    let trimmed = sanitize_text(doi)
        .trim()
        .trim_end_matches('.')
        .to_lowercase();
    let stripped = trimmed
        .strip_prefix("https://doi.org/")
        .or_else(|| trimmed.strip_prefix("http://doi.org/"))
        .or_else(|| trimmed.strip_prefix("doi:"))
        .unwrap_or(&trimmed)
        .to_string();
    if DOI_RE.is_match(&stripped) {
        Ok(stripped)
    } else {
        Err(RefcheckError::InvalidInput(format!("invalid DOI: {doi}")))
    }
}

pub fn normalize_arxiv_id(value: &str) -> Result<String> {
    let trimmed = sanitize_text(value).trim().to_lowercase();
    let stripped = trimmed
        .strip_prefix("https://arxiv.org/abs/")
        .or_else(|| trimmed.strip_prefix("http://arxiv.org/abs/"))
        .or_else(|| trimmed.strip_prefix("arxiv:"))
        .unwrap_or(&trimmed)
        .to_string();
    if ARXIV_RE.is_match(&stripped) {
        Ok(stripped)
    } else {
        Err(RefcheckError::InvalidInput(format!(
            "invalid arXiv ID: {value}"
        )))
    }
}

pub fn split_authors(value: &str) -> Vec<String> {
    value
        .split(';')
        .flat_map(|part| part.split(" and "))
        .map(sanitize_text)
        .filter(|part| !part.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_doi() {
        let doi = normalize_doi("https://doi.org/10.1145/3375637.3392412").expect("valid DOI");
        assert_eq!(doi, "10.1145/3375637.3392412");
    }

    #[test]
    fn rejects_invalid_doi() {
        assert!(normalize_doi("nope").is_err());
    }

    #[test]
    fn normalizes_arxiv() {
        let arxiv = normalize_arxiv_id("arXiv:1706.03762v7").expect("valid arXiv");
        assert_eq!(arxiv, "1706.03762v7");
    }

    #[test]
    fn split_author_list() {
        let authors = split_authors("Alice A.; Bob B. and Carol C.");
        assert_eq!(authors, vec!["Alice A.", "Bob B.", "Carol C."]);
    }
}
