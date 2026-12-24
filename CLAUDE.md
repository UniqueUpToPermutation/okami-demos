# okami-demos

Demo games built on okami, which is the `.okami` git submodule: a separate
repository and a separate Cargo workspace.

okami's agent guide is imported below. It is written from inside `.okami`:

- Its paths (`crates/okami-*`, `docs/agents/...`) are relative to `.okami/`.
- Run its commands from `.okami/`, except `cargo run -p app`, which runs here.
- Its `--workspace` rule for `cargo check`, `clippy` and `test` applies in this
  workspace too.

@.okami/AGENTS.md
