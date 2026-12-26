# Documentation

This directory is the maintained reference library for Irondahl. Each document has one primary responsibility; other documents should link to it instead of copying its rules.

## Authority and document ownership

| Source | Authority |
|---|---|
| [../README.md](../README.md) | Concise project overview, shipped feature summary, setup, and release targets. |
| [../ROADMAP.md](../ROADMAP.md) | The only project-wide authority for unfinished work, priorities, dependencies, and milestone sequencing. |
| [design-principles.md](design-principles.md) | Canonical high-level product identity, principles, and constraints. |
| [design/](design/README.md) | Detailed intended behavior, system design decisions, and acceptance criteria. |
| [architecture.md](architecture.md) | Codebase structure, state ownership, module responsibilities, and dependency boundaries. |
| [systems/](systems/README.md) | Current implementation behavior, data contracts, and operational details. |
| [development-process.md](development-process.md) | Engineering workflow, review practices, and documentation maintenance. |
| [../CHANGELOG.md](../CHANGELOG.md) | Completed work in the current development line. |
| [../CHANGELOG-HISTORY.md](../CHANGELOG-HISTORY.md) | Completed work from earlier development lines and releases. |
| [../RELEASE-NOTES.md](../RELEASE-NOTES.md) | Concise, manually authored player-facing summary for the next or latest release. |

## Supporting references

- [Android build](android-build.md) — Android CI builds, storage, and local project setup.
- [itch.io publishing](itchio-publishing.md) — GitHub Actions and Butler publishing reference.
- [archive/](archive/) — superseded planning material retained only for historical context.

## Maintenance rules

1. Keep one authoritative home for each principle, decision, or instruction. Other documents should link to it rather than reproduce it.
2. Keep the roadmap about unfinished work and sequencing. Do not use design specifications or system references as alternate progress trackers.
3. Design specifications describe intended behavior, boundaries, and acceptance criteria. They must distinguish settled decisions from open questions and must not imply that planned behavior is implemented.
4. System references describe current implementation and its contracts. They may identify known gaps, but future goals belong in the roadmap or a design specification.
5. Architecture documentation describes code responsibilities and dependency rules, not detailed gameplay design.
6. Development-process documentation describes how work is carried out and maintained, not what the game should become.
7. When a decision changes, update its authoritative document and remove or replace stale copies. Preserve useful rationale in a clearly marked historical record when needed.
8. Issues and conversations may contain useful context, but once a decision is adopted into the repository, link to the canonical document instead of treating the discussion as a parallel specification.
