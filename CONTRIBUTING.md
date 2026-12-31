# Contributing

Use a dedicated branch or worktree and check the [codebase map](CODEBASE_MAP.md) before starting. Describe the workflow you changed and provide a short reproduction with OS and toolchain. Run from the workspace root:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --release --locked
cargo deny --locked check
```

Keep local data, credentials and private terminal output out of commits, screenshots, diagnostics and CI logs. Include licensing details when adding dependencies or assets. See [alpha acceptance](docs/ALPHA_ACCEPTANCE.md) for runtime validation.
