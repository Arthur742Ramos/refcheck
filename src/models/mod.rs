use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Source {
    #[value(name = "semantic-scholar")]
    SemanticScholar,
    #[value(name = "crossref")]
    Crossref,
    #[value(name = "dblp")]
    Dblp,
    #[value(name = "openalex")]
    OpenAlex,
    #[value(name = "arxiv")]
    Arxiv,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::SemanticScholar => "semantic-scholar",
            Source::Crossref => "crossref",
            Source::Dblp => "dblp",
            Source::OpenAlex => "openalex",
            Source::Arxiv => "arxiv",
        }
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Json,
    Text,
    Bibtex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Paper {
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
    pub url: Option<String>,
    pub source: Source,
    pub score: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationInput {
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<i32>,
    pub venue: Option<String>,
    pub doi: Option<String>,
    pub arxiv_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Correction {
    pub field: String,
    pub provided: Option<String>,
    pub suggested: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimilarityBreakdown {
    pub title: f64,
    pub authors: f64,
    pub year: f64,
    pub venue: f64,
    pub total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerificationResult {
    pub citation: CitationInput,
    pub matched: bool,
    pub confidence: f64,
    pub threshold: f64,
    pub score_breakdown: Option<SimilarityBreakdown>,
    pub best_match: Option<Paper>,
    pub corrections: Vec<Correction>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyFileEntryResult {
    pub key: String,
    pub result: VerificationResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchBibtexItemResult {
    pub index: usize,
    pub input: String,
    pub success: bool,
    pub bibtex: Option<String>,
    pub paper: Option<Paper>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CommandOutcome {
    pub json: Value,
    pub text: String,
    pub bibtex: Option<String>,
    pub verification_failed: bool,
}

impl CommandOutcome {
    pub fn new(json: Value, text: String) -> Self {
        Self {
            json,
            text,
            bibtex: None,
            verification_failed: false,
        }
    }

    pub fn with_bibtex(mut self, bibtex: String) -> Self {
        self.bibtex = Some(bibtex);
        self
    }

    pub fn verification_failed(mut self, value: bool) -> Self {
        self.verification_failed = value;
        self
    }
}
