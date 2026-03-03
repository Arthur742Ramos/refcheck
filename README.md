# refcheck

`refcheck` is a Rust CLI for bibliography verification and citation cross-validation.

## Features

- `search` — Search papers by keywords across Semantic Scholar, CrossRef, DBLP, OpenAlex, arXiv
- `search-author` — Find papers by author name
- `lookup-doi` — Resolve paper metadata by DOI
- `lookup-arxiv` — Resolve paper metadata by arXiv ID
- `verify` — Validate citation metadata with confidence score and correction hints
- `bibtex` — Generate sanitized BibTeX entry by DOI/arXiv/title
- `bibtex-batch` — Generate BibTeX in batch from JSON or line-based files
- `verify-file` — Verify all entries in a `.bib` file

## Install

```bash
cargo install --path .
```

## Usage

```bash
refcheck search "transformer language model"
refcheck search-author "Geoffrey Hinton"
refcheck lookup-doi 10.1145/3375637.3392412
refcheck lookup-arxiv 1706.03762
refcheck verify --title "Attention Is All You Need" --authors "Ashish Vaswani; Noam Shazeer" --year 2017 --venue NeurIPS
refcheck bibtex --doi 10.1145/3375637.3392412 --format bibtex
refcheck bibtex-batch references.txt --format bibtex
refcheck verify-file references.bib
```

## Output formats

- `--format json` (default)
- `--format text`
- `--format bibtex` (for bibtex/bibtex-batch)

## Exit codes

- `0`: success
- `1`: operational/input/runtime error
- `2`: verification failed (`verify`, `verify-file`)

## Cache

SQLite cache is enabled by default (`.refcheck-cache.sqlite`) and can be disabled with `--no-cache`.

## Development

```bash
cargo fmt
cargo clippy --all-targets --all-features -- -D warnings
cargo test
```
