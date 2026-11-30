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

## 2. Development workflow

For a development task:

1. Inspect the current branch and implementation, roadmap, relevant design/architecture/system documents, and related issues.
2. Establish a coherent outcome, dependencies, acceptance criteria, and any genuinely unresolved design decisions.
3. Group related work that shares dependencies, state, interfaces, or validation into one meaningful milestone.
4. Implement the integrated change, including appropriate tests, assets, and documentation.
5. Review the complete change set for correctness, integration gaps, regressions, platform implications, and unintended scope.
6. Update the roadmap and changelog according to their responsibilities.
7. Open one substantial, reviewable PR for the milestone and report its status and limitations.

Prefer fewer meaningful milestone PRs over artificial micro-PRs. Use intermediate commits as useful checkpoints. Split work when parts are independently useful, have separate dependencies or release boundaries, or would otherwise be unsafe to review together. Do not add unrelated cleanup or speculative features to inflate a milestone.

Ask the project owner only when an important decision cannot be resolved from established project direction. Do not repeatedly ask for routine implementation details already settled in project documentation.

## 3. Git and pull requests

- Implement features, fixes, and refactors on dedicated branches.
- Target main with milestone-level pull requests.
- Keep commits descriptive; commit count does not determine PR scope.
- Describe the goal, integrated changes, important decisions, validation, and remaining limitations.
- Do not merge PRs manually or bypass the owner's review and established CI/merge process.
- Documentation-only workflow or policy changes may be committed directly to main when the owner explicitly requests it. This does not authorize direct pushes of implementation changes.

The owner has automation that monitors PR checks, merges when checks pass, and reports failures. Once a PR is ready, hand control back rather than repeatedly polling CI.

## 4. Engineering and validation

Follow [architecture.md](docs/architecture.md) and [development-process.md](docs/development-process.md) for detailed engineering rules. In particular:

- Keep gameplay rules and authoritative state independent of rendering and platform input where practical.
- Give state one clear owner; use stable identifiers for persistent entities and references.
- Keep module responsibilities and dependency directions explicit.
- Prefer maintainable data flow over premature abstractions or new dependencies.
- Preserve existing behavior and meaningful player data unless a deliberate design change requires otherwise.
- Version and validate persistent schemas; use explicit migrations and recoverable backups when warranted.
- Add focused tests for changed behavior, invariants, compatibility, and regression-prone boundaries.
- Keep desktop and Android behavior viable; platform adapters may differ, gameplay rules should not.
- Do not claim automated tests establish physical-device behavior or subjective gameplay quality.

The AI development environment may not have the Rust toolchain or required dependencies. Do not attempt local builds or test execution where the repository's established workflow assigns that responsibility to CI. Review test code and CI configuration, then report validation accurately without claiming checks that were not run.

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
