use crate::models::{CitationInput, Paper};
use crate::utils::normalize::{normalize_for_match, split_authors};

#[derive(Debug, Clone)]
pub struct ParsedBibEntry {
    pub key: String,
    pub citation: CitationInput,
}

pub fn sanitize_bibtex_value(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '\\' => escaped.push_str("\\\\"),
            '{' => escaped.push_str("\\{"),
            '}' => escaped.push_str("\\}"),
            '"' => escaped.push_str("\\\""),
            _ => escaped.push(ch),
        }
    }
    escaped.trim().to_string()
}

pub fn generate_citation_key(paper: &Paper) -> String {
    let first_author = paper
        .authors
        .first()
        .map(|author| {
            author
                .split_whitespace()
                .last()
                .unwrap_or("ref")
                .to_lowercase()
        })
        .unwrap_or_else(|| "ref".to_string());
    let year = paper
        .year
        .map(|value| value.to_string())
        .unwrap_or_else(|| "nd".to_string());
    let keyword = normalize_for_match(&paper.title)
        .split_whitespace()
        .next()
        .unwrap_or("paper")
        .to_lowercase();
    format!("{first_author}{year}{keyword}")
}

pub fn to_bibtex_entry(paper: &Paper) -> String {
    let key = generate_citation_key(paper);
    let authors = paper
        .authors
        .iter()
        .map(|author| sanitize_bibtex_value(author))
        .collect::<Vec<_>>()
        .join(" and ");
    let title = sanitize_bibtex_value(&paper.title);
    let venue = sanitize_bibtex_value(paper.venue.as_deref().unwrap_or("Unknown Venue"));
    let year = paper
        .year
        .map(|value| value.to_string())
        .unwrap_or_else(|| "0000".to_string());
    let doi = paper
        .doi
        .as_deref()
        .map(sanitize_bibtex_value)
        .unwrap_or_default();
    let url = paper
        .url
        .as_deref()
        .map(sanitize_bibtex_value)
        .unwrap_or_default();
    let mut fields = vec![
        format!("  title = {{{title}}}"),
        format!("  author = {{{authors}}}"),
        format!("  year = {{{year}}}"),
        format!("  journal = {{{venue}}}"),
    ];
    if !doi.is_empty() {
        fields.push(format!("  doi = {{{doi}}}"));
    }
    if !url.is_empty() {
        fields.push(format!("  url = {{{url}}}"));
    }
    if let Some(arxiv) = &paper.arxiv_id {
        fields.push(format!("  eprint = {{{}}}", sanitize_bibtex_value(arxiv)));
        fields.push("  archivePrefix = {arXiv}".to_string());
    }
    format!("@article{{{key},\n{}\n}}", fields.join(",\n"))
}

pub fn parse_bib_entries(content: &str) -> Vec<ParsedBibEntry> {
    let mut entries = Vec::new();
    let mut cursor = 0usize;
    let bytes = content.as_bytes();

    while cursor < bytes.len() {
        if bytes[cursor] != b'@' {
            cursor += 1;
            continue;
        }
        let Some(open_brace_rel) = content[cursor..].find('{') else {
            break;
        };
        let open_brace = cursor + open_brace_rel;
        let mut depth: isize = 0;
        let mut end_idx = None;
        for (idx, ch) in content[open_brace..].char_indices() {
            match ch {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end_idx = Some(open_brace + idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end_idx) = end_idx else {
            break;
        };
        if let Some(entry) = parse_single_entry(&content[cursor..=end_idx]) {
            entries.push(entry);
        }
        cursor = end_idx + 1;
    }

    entries
}

fn parse_single_entry(entry: &str) -> Option<ParsedBibEntry> {
    let open = entry.find('{')?;
    let inner = entry.get((open + 1)..(entry.len().saturating_sub(1)))?;
    let mut split = inner.splitn(2, ',');
    let key = split.next()?.trim().to_string();
    let body = split.next()?.trim();
    let fields = split_top_level(body);

    let mut title = None;
    let mut authors = Vec::new();
    let mut year = None;
    let mut venue = None;
    let mut doi = None;
    let mut arxiv_id = None;

    for field in fields {
        let mut pair = field.splitn(2, '=');
        let name = pair.next()?.trim().to_lowercase();
        let value = strip_enclosure(pair.next()?.trim());
        if value.is_empty() {
            continue;
        }
        match name.as_str() {
            "title" => title = Some(value.to_string()),
            "author" => authors = split_authors(value),
            "year" => year = value.parse::<i32>().ok(),
            "journal" | "booktitle" => venue = Some(value.to_string()),
            "doi" => doi = Some(value.to_string()),
            "eprint" => arxiv_id = Some(value.to_string()),
            _ => {}
        }
    }

    let title = title?;
    Some(ParsedBibEntry {
        key,
        citation: CitationInput {
            title,
            authors,
            year,
            venue,
            doi,
            arxiv_id,
        },
    })
}

fn split_top_level(body: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut brace_depth = 0isize;
    let mut in_quotes = false;
    for (idx, ch) in body.char_indices() {
        match ch {
            '{' if !in_quotes => brace_depth += 1,
            '}' if !in_quotes => brace_depth -= 1,
            '"' => in_quotes = !in_quotes,
            ',' if brace_depth == 0 && !in_quotes => {
                let part = body[start..idx].trim();
                if !part.is_empty() {
                    parts.push(part);
                }
                start = idx + 1;
            }
            _ => {}
        }
    }
    let tail = body[start..].trim().trim_end_matches(',');
    if !tail.is_empty() {
        parts.push(tail);
    }
    parts
}

fn strip_enclosure(value: &str) -> &str {
    let trimmed = value.trim().trim_end_matches(',');
    if trimmed.len() >= 2
        && ((trimmed.starts_with('{') && trimmed.ends_with('}'))
            || (trimmed.starts_with('"') && trimmed.ends_with('"')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use crate::models::Source;

    use super::{parse_bib_entries, sanitize_bibtex_value, to_bibtex_entry};

    #[test]
    fn escapes_bibtex_values() {
        let escaped = sanitize_bibtex_value("A {title} with \"quotes\"");
        assert_eq!(escaped, "A \\{title\\} with \\\"quotes\\\"");
    }

    #[test]
    fn generates_bibtex_entry() {
        let paper = crate::models::Paper {
            title: "Attention Is All You Need".to_string(),
            authors: vec!["Ashish Vaswani".to_string()],
            year: Some(2017),
            venue: Some("NeurIPS".to_string()),
            doi: Some("10.5555/3295222.3295349".to_string()),
            arxiv_id: Some("1706.03762".to_string()),
            url: Some("https://arxiv.org/abs/1706.03762".to_string()),
            source: Source::Arxiv,
            score: Some(1.0),
        };
        let bibtex = to_bibtex_entry(&paper);
        assert!(bibtex.contains("@article{vaswani2017attention"));
        assert!(bibtex.contains("archivePrefix = {arXiv}"));
    }

    #[test]
    fn parses_simple_bib_file() {
        let input = r#"
@article{vaswani2017attention,
  title = {Attention Is All You Need},
  author = {Ashish Vaswani and Noam Shazeer},
  year = {2017},
  journal = {NeurIPS},
  doi = {10.5555/3295222.3295349}
}
"#;
        let entries = parse_bib_entries(input);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].key, "vaswani2017attention");
        assert_eq!(entries[0].citation.year, Some(2017));
        assert_eq!(entries[0].citation.authors.len(), 2);
    }
}
