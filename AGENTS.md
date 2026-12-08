# AGENTS.md

Instructions for AI agents and automated contributors working on **The Ever-Unfolding Saga (TEUS)**.

## 1. Start with the repository's sources of truth

Inspect the current repository state and the documents relevant to the task before making changes. Use each document only for its intended responsibility:

- [Project overview](README.md): concise introduction, shipped capabilities, setup, and release targets.
- [Roadmap](ROADMAP.md): authoritative unfinished work, priorities, dependencies, and milestone sequencing.
- [Documentation index](docs/README.md): complete documentation map and authority rules.
- [Canonical design principles](docs/design-principles.md): high-level product decisions and constraints.
- [Design specifications](docs/design/README.md): detailed intended behavior and future system contracts.
- [Architecture](docs/architecture.md): code ownership, module boundaries, and technical dependency rules.
- [System references](docs/systems/): current implementation behavior and contracts.
- [Development process](docs/development-process.md): engineering workflow, review, and documentation practices.
- [CHANGELOG.md](CHANGELOG.md): completed work in the current development line.
- [CHANGELOG-HISTORY.md](CHANGELOG-HISTORY.md): completed work from earlier development lines.
- [RELEASE-NOTES.md](RELEASE-NOTES.md): concise, manually authored player-facing release summary.

Do not treat old issues, archived plans, conversations, or superseded specifications as current authority. When sources conflict, identify the conflict and resolve it using the authority rules in [docs/README.md](docs/README.md); do not silently choose the easiest interpretation.

## 2. Follow the maintained development process

Use [development-process.md](docs/development-process.md) as the canonical source for engineering practices, milestone planning, branching, pull requests, and documentation maintenance. Prefer coherent milestone deliveries over artificial micro-PRs, but do not inflate scope or bundle unrelated cleanup.

Before implementation, inspect the current repository state, roadmap, relevant design and architecture documents, current system references, and related issues. Resolve requirements from established project decisions before asking the owner. The owner is the final authority on product direction and unresolved design choices.

## 3. Pull request and CI constraints

- Use dedicated branches and pull requests for implementation changes.
- During the active `v0.53.x` milestone, assign every PR to `right-ward` and GitHub milestone ID `15`; follow the owner’s explicit assignment for later milestones. See [development-process.md](docs/development-process.md).
- Do not merge PRs manually or bypass the owner's review and established CI/merge process.
- The owner has automation that monitors PR checks and merges when they pass. Once a PR is ready, hand control back rather than repeatedly polling CI.
- Documentation-only workflow or policy changes may be committed directly to main only when the owner explicitly requests it.

## 4. AI environment and validation

Follow [architecture.md](docs/architecture.md) and [development-process.md](docs/development-process.md) for engineering standards and validation boundaries.

Do not add or run automated Rust/application test suites locally or in GitHub Actions. Existing Rust test code may remain, but do not expand or execute it. The lightweight shell-script checks that validate release metadata and release-workflow coordination are explicitly allowed in PR checks; keep those focused checks. Do not use `cargo clippy --all-targets`, because it compiles Rust test and benchmark targets; keep Clippy scoped to the normal library and binary targets.

Use formatting, Clippy, and required build/package integrity checks as appropriate. Do not attempt local builds or test execution. The project owner is responsible for manual runtime verification and playtesting on physical devices. Report validation accurately, and do not claim automated checks establish physical-device behavior or subjective gameplay quality.

## 5. Gameplay, content, and assets

Use [design-principles.md](docs/design-principles.md) and the relevant detailed specifications as the authority for product direction. Do not restate or invent competing versions of those principles in code comments, task notes, or unrelated documentation.

Keep content data-driven where appropriate, preserve authored-content precedence, and maintain clear boundaries between engine code, gameplay logic, and content assets. Respect asset provenance and licensing. Use placeholders when final art is unavailable; artwork production must not block independent gameplay, architecture, or validation work. See the relevant presentation and content specifications for asset contracts.

## 6. Documentation ownership

Follow the document hierarchy in [docs/README.md](docs/README.md). Do not duplicate full rules across documents:

- Put a principle in its canonical design document.
- Put detailed intended behavior and acceptance criteria in the relevant design specification.
- Put code responsibilities and dependency rules in architecture documentation.
- Put actual current behavior and implementation contracts in system references.
- Put unfinished work and sequencing only in the roadmap.
- Put completed work in the changelog.

When another document needs the information, link to the authoritative source and include only the context needed to explain its own scope. Mark superseded material clearly; do not leave it looking like an active specification.

## 7. Collaboration and reporting

The project owner is the final authority on game direction and design decisions. Follow explicit decisions, explain meaningful trade-offs when proposing alternatives, and be transparent about incomplete work and limitations.

A completion report should state the outcome, important decisions, PR and relevant commits, documentation/roadmap changes, validation actually performed, and remaining work. Distinguish shipped behavior from intended or future behavior.
