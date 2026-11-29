# Contributing to Sortie

Before opening a pull request, the three checks must pass locally:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Read [CLAUDE.md](CLAUDE.md) first. It covers the architecture (core logic stays free of GPUI),
the safety rules for file operations, and the Rust conventions this project follows.
