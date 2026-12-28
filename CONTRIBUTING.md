# Contributing to Daphne

Thank you for your interest in contributing to **Daphne**!

## License & Contributions

Daphne is licensed under the **Apache License, Version 2.0** (see [LICENSE](LICENSE)).

In accordance with Section 5 of the Apache License 2.0, unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this project (including pull requests, patches, documentation, and assets) shall be licensed under the **Apache License 2.0**, without any additional terms or conditions.

## SPDX License Headers

Every new source file you add must include the standard SPDX header at the top of the file:

```rust
// SPDX-FileCopyrightText: 2026 aelthrin
// SPDX-License-Identifier: Apache-2.0
```

(Use the appropriate comment syntax for non-Rust files, e.g. `;` for `.iss` files or `#` for YAML/scripts.)

## Pull Request Checklist

1. Run `cargo test` and verify all tests pass with zero errors.
2. Run `cargo build --release` and verify the build completes cleanly.
3. Ensure all newly added source files include the required SPDX header (automatically checked by GitHub Actions).
4. Keep changes focused, clean, and well-described in your pull request.
