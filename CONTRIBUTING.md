# Contributing to Kybos

English · [Русский](CONTRIBUTING.ru.md)

Thanks for helping with Kybos. These few rules keep the issues and the discussions easy to follow.

## Language

Issues, discussions, pull requests and review comments are accepted in English only, so that everyone can follow them.

## Where to post

| You have | Post it in |
| --- | --- |
| A bug: Kybos crashes, does the wrong thing or shows something wrong | [Issues](https://github.com/Ars-Mond/Kybos/issues/new/choose), the bug report form |
| A concrete feature request | [Issues](https://github.com/Ars-Mond/Kybos/issues/new/choose), the feature request form |
| A question about installing or using Kybos | [Discussions, Q&A](https://github.com/Ars-Mond/Kybos/discussions/categories/q-a) |
| An idea you would like to talk over first | [Discussions, Ideas](https://github.com/Ars-Mond/Kybos/discussions/categories/ideas) |

Search the open and closed issues and the discussions first. If your topic is already there, add to it instead of opening a new one. Keep to one topic per issue.

## A good bug report

The bug report form asks for the following. The more of it you give, the sooner the bug can be found:

- the Kybos version (**Settings → About**, or `kybos --version`) and how you installed it;
- the operating system and its version;
- the Blender builds involved;
- the steps to reproduce, what you expected and what happened instead;
- the log: **Settings → About → Open log**, or `kybos.log` in the folder listed under [Files and environment variables](README.md#files-and-environment-variables). Start Kybos with `KYBOS_LOG=debug` for more detail;
- a screenshot, if the problem shows in the window.

## Pull requests

- Open pull requests against `develop`. `master` only receives releases.
- For anything bigger than a small fix, open an issue or a discussion first, so that the approach is agreed on before the code is written.
- Keep one change per pull request.
- Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/): `feat: ...`, `fix: ...`, `docs: ...`, `ci: ...`.
- Code comments are in English and describe the code as it is.
- New behaviour comes with tests. A bug fix starts with a test that fails without the fix.
- Before you push, run:

```sh
cargo fmt --all
cargo clippy --all-targets --all-features -- -D warnings
cargo test --all-features
```

[Building from source](README.md#building-from-source) lists the toolchain and the system packages. The pull request template has a short checklist; attach screenshots when the interface changes.

## License

Kybos is licensed under the [GNU Affero General Public License 3.0](LICENSE). By contributing, you agree that your contribution is licensed under it too.
