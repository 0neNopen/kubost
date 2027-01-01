# Contributing

Use a feature branch, keep platform calls out of the deterministic model, and explain visible behavior changes. Include a regression test for each bug fix. Use disposable local paths and synthetic media for illustrations.

Run these checks from the repository root on Windows 11 after caching the locked dependencies.

```powershell
cargo fmt --check
cargo clippy --offline --all-targets -- -D warnings
cargo test --offline
cargo build --release --offline --target-dir target/phase3b-release
git diff --check
```

For rendering, scheduling or memory changes, also build and run the [isolated probe](docs/IMPLEMENTATION_PLAN.md). Report display scale, driver context, CPU sampling window and both total and private working set. Keep binary artifacts and local reports outside version control.

Preserve the native stack and offline operation. Keep provider tests synthetic. Use the isolated probe without real lookups. Review changes to Windows feature flags, COM ownership, callback teardown and persistent data formats explicitly. Contributions are licensed under the [MIT license](LICENSE).
