use std::path::PathBuf;

use clap::{Parser, Subcommand};
use refcheck::cache::sqlite::SqliteCache;
use refcheck::commands::{bibtex, lookup, search, verify};
use refcheck::models::{CitationInput, OutputFormat, Source};
use refcheck::utils::normalize::split_authors;
use refcheck::{AppContext, RefcheckError, Result};

#[derive(Debug, Parser)]
#[command(
    name = "refcheck",
    version,
    about = "Bibliography verification and citation cross-validation"
)]
struct Cli {
    #[arg(long, value_enum, default_value_t = OutputFormat::Json, global = true)]
    format: OutputFormat,
    #[arg(long, default_value_t = 10, global = true)]
    max_results: usize,
    #[arg(
        long,
        value_enum,
        value_delimiter = ',',
        default_value = "semantic-scholar,crossref,dblp,openalex,arxiv",
        global = true
    )]
    sources: Vec<Source>,
    #[arg(long, default_value = ".refcheck-cache.sqlite", global = true)]
    cache_path: PathBuf,
    #[arg(long, default_value_t = false, global = true)]
    no_cache: bool,
    #[arg(long, default_value_t = false, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Search {
        query: String,
    },
    SearchAuthor {
        author: String,
    },
    LookupDoi {
        doi: String,
    },
    LookupArxiv {
        arxiv_id: String,
    },
    Verify {
        #[arg(long)]
        title: String,
        #[arg(long)]
        authors: Option<String>,
        #[arg(long)]
        year: Option<i32>,
        #[arg(long)]
        venue: Option<String>,
        #[arg(long)]
        doi: Option<String>,
        #[arg(long)]
        arxiv_id: Option<String>,
        #[arg(long, default_value_t = 0.75)]
        threshold: f64,
    },
    Bibtex {
        #[arg(long)]
        doi: Option<String>,
        #[arg(long)]
        arxiv_id: Option<String>,
        #[arg(long)]
        title: Option<String>,
    },
    BibtexBatch {
        input: PathBuf,
    },
    VerifyFile {
        input: PathBuf,
        #[arg(long, default_value_t = 0.75)]
        threshold: f64,
    },
}

#[tokio::main]
async fn main() {
    let cli = Cli::parse();
    let format = cli.format;
    let code = match run(cli).await {
        Ok(code) => code,
        Err(error) => {
            emit_error(format, &error);
            1
        }
    };
    std::process::exit(code);
}

async fn run(cli: Cli) -> Result<i32> {
    let cache = if cli.no_cache {
        None
    } else {
        Some(SqliteCache::new(cli.cache_path)?)
    };
    let context = AppContext::new(cache, cli.verbose)?;
    let outcome = match cli.command {
        Commands::Search { query } => {
            search::run_search(&context, &query, &cli.sources, cli.max_results).await?
        }
        Commands::SearchAuthor { author } => {
            search::run_search_author(&context, &author, &cli.sources, cli.max_results).await?
        }
        Commands::LookupDoi { doi } => lookup::run_lookup_doi(&context, &doi, &cli.sources).await?,
        Commands::LookupArxiv { arxiv_id } => {
            lookup::run_lookup_arxiv(&context, &arxiv_id, &cli.sources).await?
        }
        Commands::Verify {
            title,
            authors,
            year,
            venue,
            doi,
            arxiv_id,
            threshold,
        } => {
            let citation = CitationInput {
                title,
                authors: authors.map(|s| split_authors(&s)).unwrap_or_default(),
                year,
                venue,
                doi,
                arxiv_id,
            };
            verify::run_verify(&context, citation, &cli.sources, cli.max_results, threshold).await?
        }
        Commands::Bibtex {
            doi,
            arxiv_id,
            title,
        } => {
            bibtex::run_bibtex(
                &context,
                doi,
                arxiv_id,
                title,
                &cli.sources,
                cli.max_results,
            )
            .await?
        }
        Commands::BibtexBatch { input } => {
            bibtex::run_bibtex_batch(&context, &input, &cli.sources, cli.max_results).await?
        }
        Commands::VerifyFile { input, threshold } => {
            verify::run_verify_file(&context, &input, &cli.sources, cli.max_results, threshold)
                .await?
        }
    };
    emit_output(cli.format, &outcome)?;
    if outcome.verification_failed {
        Ok(2)
    } else {
        Ok(0)
    }
}

fn emit_output(format: OutputFormat, outcome: &refcheck::models::CommandOutcome) -> Result<()> {
    match format {
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&outcome.json)?);
            Ok(())
        }
        OutputFormat::Text => {
            println!("{}", outcome.text);
            Ok(())
        }
        OutputFormat::Bibtex => {
            if let Some(bibtex) = &outcome.bibtex {
                println!("{bibtex}");
                Ok(())
            } else {
                Err(RefcheckError::UnsupportedOutputFormat)
            }
        }
    }
}

fn emit_error(format: OutputFormat, error: &RefcheckError) {
    match format {
        OutputFormat::Json => {
            println!(
                "{}",
                serde_json::json!({
                    "ok": false,
                    "error": error.to_string(),
                })
            );
        }
        OutputFormat::Text | OutputFormat::Bibtex => {
            eprintln!("{error}");
        }
    }
}
