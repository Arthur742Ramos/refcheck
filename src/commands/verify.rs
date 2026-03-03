use std::path::Path;

use serde_json::json;

use crate::apis;
use crate::models::{
    CitationInput, CommandOutcome, Correction, Paper, SimilarityBreakdown, Source,
    VerificationResult, VerifyFileEntryResult,
};
use crate::utils::bibtex::parse_bib_entries;
use crate::utils::normalize::{normalize_arxiv_id, normalize_doi, sanitize_text};
use crate::utils::similarity::{author_similarity, citation_confidence, string_similarity};
use crate::{AppContext, RefcheckError, Result};

pub async fn run_verify(
    context: &AppContext,
    mut citation: CitationInput,
    sources: &[Source],
    max_results: usize,
    threshold: f64,
) -> Result<CommandOutcome> {
    citation.title = sanitize_text(&citation.title);
    citation.venue = citation.venue.map(|venue| sanitize_text(&venue));
    citation.authors = citation
        .authors
        .into_iter()
        .map(|author| sanitize_text(&author))
        .filter(|author| !author.is_empty())
        .collect();

    if citation.title.is_empty() {
        return Err(RefcheckError::InvalidInput(
            "citation title cannot be empty".to_string(),
        ));
    }

    let result = verify_citation(context, citation, sources, max_results, threshold).await?;
    let verification_failed = !result.matched;
    let text = format_verify_text(&result);
    Ok(CommandOutcome::new(
        json!({
            "result": result,
        }),
        text,
    )
    .verification_failed(verification_failed))
}

pub async fn run_verify_file(
    context: &AppContext,
    input: &Path,
    sources: &[Source],
    max_results: usize,
    threshold: f64,
) -> Result<CommandOutcome> {
    let content = std::fs::read_to_string(input)?;
    let entries = parse_bib_entries(&content);
    if entries.is_empty() {
        return Err(RefcheckError::InvalidInput(
            "no BibTeX entries were parsed from input file".to_string(),
        ));
    }

    let mut results = Vec::with_capacity(entries.len());
    let mut failed = 0usize;
    for entry in entries {
        let verification =
            verify_citation(context, entry.citation, sources, max_results, threshold).await?;
        if !verification.matched {
            failed += 1;
        }
        results.push(VerifyFileEntryResult {
            key: entry.key,
            result: verification,
        });
    }
    let verified = results.len();
    let passed = verified - failed;
    let verification_failed = failed > 0;

    let mut lines = vec![
        format!("Verified entries: {verified}"),
        format!("Passed: {passed}"),
        format!("Failed: {failed}"),
    ];
    for item in &results {
        lines.push(format!(
            "- {} => confidence {:.3} [{}]",
            item.key,
            item.result.confidence,
            if item.result.matched { "ok" } else { "failed" }
        ));
    }

    Ok(CommandOutcome::new(
        json!({
            "summary": {
                "verified": verified,
                "passed": passed,
                "failed": failed,
            },
            "results": results,
        }),
        lines.join("\n"),
    )
    .verification_failed(verification_failed))
}

pub async fn verify_citation(
    context: &AppContext,
    mut citation: CitationInput,
    sources: &[Source],
    max_results: usize,
    threshold: f64,
) -> Result<VerificationResult> {
    let mut warnings = Vec::new();
    if let Some(doi) = citation.doi.take() {
        citation.doi = Some(normalize_doi(&doi)?);
    }
    if let Some(arxiv_id) = citation.arxiv_id.take() {
        citation.arxiv_id = Some(normalize_arxiv_id(&arxiv_id)?);
    }

    let candidates = if let Some(doi) = citation.doi.as_deref() {
        let mut result = Vec::new();
        for source in sources {
            match apis::lookup_doi_by_source(context, *source, doi).await {
                Ok(Some(paper)) => result.push(paper),
                Ok(None) | Err(RefcheckError::NotFound(_)) => {}
                Err(error) => warnings.push(format!("{source}: {error}")),
            }
        }
        result
    } else if let Some(arxiv_id) = citation.arxiv_id.as_deref() {
        let mut result = Vec::new();
        for source in sources {
            match apis::lookup_arxiv_by_source(context, *source, arxiv_id).await {
                Ok(Some(paper)) => result.push(paper),
                Ok(None) | Err(RefcheckError::NotFound(_)) => {}
                Err(error) => warnings.push(format!("{source}: {error}")),
            }
        }
        result
    } else {
        let mut result = Vec::new();
        for source in sources {
            match apis::search_by_source(context, *source, &citation.title, max_results).await {
                Ok(mut papers) => result.append(&mut papers),
                Err(error) => warnings.push(format!("{source}: {error}")),
            }
        }
        result
    };

    let candidates = apis::dedupe_papers(candidates);
    if candidates.is_empty() {
        warnings.push("No matching records found across configured sources".to_string());
        return Ok(VerificationResult {
            citation,
            matched: false,
            confidence: 0.0,
            threshold,
            score_breakdown: None,
            best_match: None,
            corrections: Vec::new(),
            warnings,
        });
    }

    let (best_match, breakdown) = select_best_match(&citation, &candidates);
    let confidence = breakdown.total;
    let matched = confidence >= threshold;
    let corrections = build_corrections(&citation, &best_match);
    if !matched {
        warnings.push(format!(
            "Confidence {:.3} is below threshold {:.3}",
            confidence, threshold
        ));
    }

    Ok(VerificationResult {
        citation,
        matched,
        confidence,
        threshold,
        score_breakdown: Some(breakdown),
        best_match: Some(best_match),
        corrections,
        warnings,
    })
}

fn select_best_match(
    citation: &CitationInput,
    candidates: &[Paper],
) -> (Paper, SimilarityBreakdown) {
    let mut best: Option<(Paper, SimilarityBreakdown)> = None;
    for candidate in candidates {
        let breakdown = citation_confidence(citation, candidate);
        if best
            .as_ref()
            .map(|(_, current)| breakdown.total > current.total)
            .unwrap_or(true)
        {
            best = Some((candidate.clone(), breakdown));
        }
    }
    best.expect("candidates must not be empty")
}

fn build_corrections(citation: &CitationInput, best_match: &Paper) -> Vec<Correction> {
    let mut corrections = Vec::new();
    if string_similarity(&citation.title, &best_match.title) < 0.97 {
        corrections.push(Correction {
            field: "title".to_string(),
            provided: Some(citation.title.clone()),
            suggested: Some(best_match.title.clone()),
        });
    }
    if !citation.authors.is_empty()
        && author_similarity(&citation.authors, &best_match.authors) < 0.9
    {
        corrections.push(Correction {
            field: "authors".to_string(),
            provided: Some(citation.authors.join("; ")),
            suggested: Some(best_match.authors.join("; ")),
        });
    }
    if citation.year != best_match.year {
        corrections.push(Correction {
            field: "year".to_string(),
            provided: citation.year.map(|year| year.to_string()),
            suggested: best_match.year.map(|year| year.to_string()),
        });
    }
    if let Some(venue) = &citation.venue {
        if let Some(expected) = &best_match.venue {
            if string_similarity(venue, expected) < 0.9 {
                corrections.push(Correction {
                    field: "venue".to_string(),
                    provided: Some(venue.clone()),
                    suggested: Some(expected.clone()),
                });
            }
        }
    }
    corrections
}

fn format_verify_text(result: &VerificationResult) -> String {
    let mut lines = vec![
        format!("Matched: {}", result.matched),
        format!("Confidence: {:.3}", result.confidence),
    ];
    if let Some(best) = &result.best_match {
        lines.push(format!("Best match: {} [{}]", best.title, best.source));
    } else {
        lines.push("Best match: none".to_string());
    }
    if !result.corrections.is_empty() {
        lines.push("Corrections:".to_string());
        for correction in &result.corrections {
            lines.push(format!(
                "- {}: {:?} -> {:?}",
                correction.field, correction.provided, correction.suggested
            ));
        }
    }
    if !result.warnings.is_empty() {
        lines.push("Warnings:".to_string());
        lines.extend(result.warnings.iter().map(|warning| format!("- {warning}")));
    }
    lines.join("\n")
}
