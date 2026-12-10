# Contributing

## Commits

Commit messages follow [Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/):

```
type(scope): summary in the imperative, at most 72 characters

Optional body explaining why the change is needed, when that is not obvious.
```

Types: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `build`, `ci`, `chore`.

Examples:

```
feat(core): parse host:port server addresses
fix(app): keep Apply disabled while applying
```

Keep commits small. Every commit should build and pass the tests.

## Before opening a pull request

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
scripts/build.ps1 -Preset dev
```

`scripts/build.ps1` configures, builds and runs `ctest` for the given preset. The toolchain is
listed in the README.
