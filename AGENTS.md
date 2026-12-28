# For agents

How to build, test and send a change stands in [CONTRIBUTING.md](CONTRIBUTING.md), and what is in which file in [How it is built](docs/how-it-is-built.md).

Each change that people notice gets a line under "Unreleased" at the top of [CHANGELOG.md](CHANGELOG.md), in the words of someone who uses the program. The releases page shows it. If there is no "Unreleased", add it.

## When a change is done

This is for those who may merge here. Everyone else opens a pull request to `main`, and that is all.

Several people and agents work here at the same time, so look at the open pull requests first and leave the branches of others alone. Open your pull request, wait until the tests are green on all three systems, and then ask the person you work for, in their language:

> Should this go live? **Yes** (out this evening), **yes, right now**, or **no** (kept in `internal`)

Never answer it yourself, and merge nothing before there is an answer. An update cannot be taken back, only followed by another one.

- **Yes:** merge it into `main`. Every evening, what is new there goes out as a small version.
- **Yes, right now:** merge it into `main`, then `gh workflow run release.yml`.
- **No:** `gh pr edit <number> --base internal`, then merge it there. It waits for the next big version. To let it out earlier, open a pull request from the same branch to `main`.

Merge with a merge commit, not with squash or rebase. Otherwise `main` and `internal` no longer see that they have the same change.

The computers of the team get all three within minutes, because they run the newest of `main` and `internal` together. If the workflow "Internal" says that the two do not fit together, merge `main` into `internal`, solve the conflict there and push it.

## A big version

Only when someone from the team asks for it. Open a pull request from `internal` to `main` and rename "Unreleased" in the changelog to the new version, like `## 0.6.0`. Once it is merged: `gh workflow run release.yml -f kind=big`.
