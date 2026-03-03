use serde_json::json;

use crate::apis;
use crate::models::{CommandOutcome, Source};
use crate::utils::normalize::{normalize_arxiv_id, normalize_doi};
use crate::{AppContext, RefcheckError, Result};

pub async fn run_lookup_doi(
    context: &AppContext,
    doi: &str,
    sources: &[Source],
) -> Result<CommandOutcome> {
    let doi = normalize_doi(doi)?;
    let mut warnings = Vec::new();
    for source in sources {
        match apis::lookup_doi_by_source(context, *source, &doi).await {
            Ok(Some(paper)) => {
                return Ok(CommandOutcome::new(
                    json!({
                        "doi": doi,
                        "paper": paper,
                        "warnings": warnings,
                    }),
                    format_lookup_text("DOI lookup", &doi, paper.title.as_str()),
                ));
            }
            Ok(None) | Err(RefcheckError::NotFound(_)) => {}
            Err(error) => warnings.push(format!("{source}: {error}")),
        }
    }
    Err(RefcheckError::NotFound(format!("no record for DOI {doi}")))
}

pub async fn run_lookup_arxiv(
    context: &AppContext,
    arxiv_id: &str,
    sources: &[Source],
) -> Result<CommandOutcome> {
    let arxiv_id = normalize_arxiv_id(arxiv_id)?;
    let mut warnings = Vec::new();
    for source in sources {
        match apis::lookup_arxiv_by_source(context, *source, &arxiv_id).await {
            Ok(Some(paper)) => {
                return Ok(CommandOutcome::new(
                    json!({
                        "arxiv_id": arxiv_id,
                        "paper": paper,
                        "warnings": warnings,
                    }),
                    format_lookup_text("arXiv lookup", &arxiv_id, paper.title.as_str()),
                ));
            }
            Ok(None) | Err(RefcheckError::NotFound(_)) => {}
            Err(error) => warnings.push(format!("{source}: {error}")),
        }
    }
    Err(RefcheckError::NotFound(format!(
        "no record for arXiv ID {arxiv_id}"
    )))
}

fn format_lookup_text(kind: &str, identifier: &str, title: &str) -> String {
    format!("{kind}: {identifier}\nMatch: {title}")
}
