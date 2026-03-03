use std::collections::HashSet;

use strsim::jaro_winkler;

use crate::models::{CitationInput, Paper, SimilarityBreakdown};
use crate::utils::normalize::normalize_for_match;

pub fn string_similarity(left: &str, right: &str) -> f64 {
    let lhs = normalize_for_match(left);
    let rhs = normalize_for_match(right);
    if lhs.is_empty() || rhs.is_empty() {
        return 0.0;
    }
    let jw = jaro_winkler(&lhs, &rhs);
    let token_overlap = token_overlap_similarity(&lhs, &rhs);
    ((jw * 0.7) + (token_overlap * 0.3)).clamp(0.0, 1.0)
}

pub fn author_similarity(provided: &[String], candidate: &[String]) -> f64 {
    if provided.is_empty() {
        return 1.0;
    }
    if candidate.is_empty() {
        return 0.0;
    }
    let mut total = 0.0;
    for provided_author in provided {
        let mut best: f64 = 0.0;
        for candidate_author in candidate {
            best = best.max(string_similarity(provided_author, candidate_author));
        }
        total += best;
    }
    (total / provided.len() as f64).clamp(0.0, 1.0)
}

pub fn citation_confidence(citation: &CitationInput, paper: &Paper) -> SimilarityBreakdown {
    let title_score = string_similarity(&citation.title, &paper.title);
    let authors_score = author_similarity(&citation.authors, &paper.authors);
    let year_score = match (citation.year, paper.year) {
        (Some(a), Some(b)) if a == b => 1.0,
        (Some(_), Some(_)) => 0.0,
        (Some(_), None) => 0.0,
        (None, _) => 1.0,
    };
    let venue_score = match (&citation.venue, &paper.venue) {
        (Some(a), Some(b)) => string_similarity(a, b),
        (Some(_), None) => 0.0,
        (None, _) => 1.0,
    };

    let mut weighted_sum = title_score * 0.55;
    let mut total_weight = 0.55;

    if !citation.authors.is_empty() {
        weighted_sum += authors_score * 0.25;
        total_weight += 0.25;
    }
    if citation.year.is_some() {
        weighted_sum += year_score * 0.1;
        total_weight += 0.1;
    }
    if citation.venue.is_some() {
        weighted_sum += venue_score * 0.1;
        total_weight += 0.1;
    }

    let total = if total_weight > 0.0 {
        weighted_sum / total_weight
    } else {
        0.0
    };

    SimilarityBreakdown {
        title: round3(title_score),
        authors: round3(authors_score),
        year: round3(year_score),
        venue: round3(venue_score),
        total: round3(total),
    }
}

fn token_overlap_similarity(left: &str, right: &str) -> f64 {
    let left_tokens: HashSet<&str> = left.split_whitespace().collect();
    let right_tokens: HashSet<&str> = right.split_whitespace().collect();
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return 0.0;
    }
    let overlap = left_tokens.intersection(&right_tokens).count() as f64;
    let denom = left_tokens.len().max(right_tokens.len()) as f64;
    overlap / denom
}

fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

#[cfg(test)]
mod tests {
    use crate::models::{CitationInput, Paper, Source};

    use super::{citation_confidence, string_similarity};

    #[test]
    fn similarity_is_high_for_close_text() {
        let score = string_similarity("Attention is all you need", "Attention Is All You Need");
        assert!(score > 0.95);
    }

    #[test]
    fn citation_score_uses_fields() {
        let citation = CitationInput {
            title: "Attention Is All You Need".into(),
            authors: vec!["Ashish Vaswani".into()],
            year: Some(2017),
            venue: Some("NeurIPS".into()),
            doi: None,
            arxiv_id: None,
        };
        let paper = Paper {
            title: "Attention Is All You Need".into(),
            authors: vec!["A. Vaswani".into()],
            year: Some(2017),
            venue: Some("Neural Information Processing Systems".into()),
            doi: None,
            arxiv_id: Some("1706.03762".into()),
            url: None,
            source: Source::Arxiv,
            score: None,
        };
        let result = citation_confidence(&citation, &paper);
        assert!(result.total > 0.75);
    }
}
