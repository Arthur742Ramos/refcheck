use assert_cmd::Command;
use mockito::{Matcher, Server};
use predicates::str::contains;
use serial_test::serial;

#[test]
#[serial]
fn search_returns_json_results() {
    let mut server = Server::new();
    let _mock = server
        .mock("GET", "/graph/v1/paper/search")
        .match_query(Matcher::Any)
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(
            r#"{
  "data": [
    {
      "title": "Attention Is All You Need",
      "authors": [{"name": "Ashish Vaswani"}],
      "year": 2017,
      "venue": "NeurIPS",
      "externalIds": {"DOI": "10.5555/3295222.3295349", "ArXiv": "1706.03762"},
      "url": "https://arxiv.org/abs/1706.03762"
    }
  ]
}"#,
        )
        .create();

    Command::new(assert_cmd::cargo::cargo_bin!("refcheck"))
        .env("REFCHECK_SEMANTIC_SCHOLAR_BASE_URL", server.url())
        .args([
            "--format",
            "json",
            "--sources",
            "semantic-scholar",
            "--no-cache",
            "search",
            "attention",
        ])
        .assert()
        .success()
        .stdout(contains("\"count\": 1"))
        .stdout(contains("Attention Is All You Need"));
}

#[test]
#[serial]
fn verify_returns_exit_code_two_on_failure() {
    let mut server = Server::new();
    let _mock = server
        .mock("GET", "/graph/v1/paper/search")
        .match_query(Matcher::Any)
        .with_status(200)
        .with_header("content-type", "application/json")
        .with_body(
            r#"{
  "data": [
    {
      "title": "Unrelated Methods for Legacy Systems",
      "authors": [{"name": "Jane Smith"}],
      "year": 2001,
      "venue": "LegacyConf",
      "externalIds": {},
      "url": "https://example.org/paper"
    }
  ]
}"#,
        )
        .create();

    Command::new(assert_cmd::cargo::cargo_bin!("refcheck"))
        .env("REFCHECK_SEMANTIC_SCHOLAR_BASE_URL", server.url())
        .args([
            "--format",
            "json",
            "--sources",
            "semantic-scholar",
            "--no-cache",
            "verify",
            "--title",
            "Attention Is All You Need",
            "--threshold",
            "0.95",
        ])
        .assert()
        .code(2)
        .stdout(contains("\"matched\": false"));
}
