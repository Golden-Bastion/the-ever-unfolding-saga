# Irondahl

![Irondahl emblem](data/assets/branding/irondahl-emblem.png)

A dark-fantasy RPG built in Rust: a personal saga set in a living world, experienced through adventure. The shipped game uses a Bevy graphical frontend while keeping gameplay and presentation models independent of the engine.

The game is inspired by the atmosphere and themes of dark fantasy: dangerous roads, forgotten places, strange characters, difficult choices, and a world that does not simply reset when a character dies.

## Features

- Procedurally generated world
- Character creation and inheritance
- Exploration and travel
- Threats and encounters
- Current turn-based combat implementation (planned direction: real-time spatial action combat)
- World reset and inheritance options on death
- Persistent world changes
- History/event tracking
- NPC memory, reactions, and faction reputation
- Quest system
- Base content loading and mod support foundation
- Bevy graphical user interface
- Keyboard interaction and clickable choices
- Optional ASCII portraits, item art, and location scenes

## Core Concept

Irondahl is a personal saga set in a living dark-fantasy world, experienced through adventure. The player shapes a character's life within a world that exists independently of them; procedural systems provide breadth while authored content creates distinctive experiences. The game focuses on meaningful interconnected pursuits rather than a full life simulator. Important actions may leave consequences beyond a single character's life.

See [Narrative Direction](docs/design/narrative-direction.md) for the creative vision and emotional priorities, [Game Vision](docs/design/game-vision.md) for the product pillars, and [Design Principles](docs/design-principles.md) for the canonical cross-project constraints.

## Project Structure

```text
irondahl
├── data
│   ├── assets
│   ├── mods
│   └── base_content.json
├── docs
│   ├── archive
│   │   └── development-plan-v0.md
│   ├── design
│   ├── systems
│   ├── README.md
│   ├── architecture.md
│   ├── design-principles.md
│   ├── development-process.md
│   ├── android-build.md
│   └── itchio-publishing.md
├── src
│   ├── content
│   ├── game
│   ├── bevy_*.rs
│   └── ...
├── AGENTS.md
├── CHANGELOG.md
├── CHANGELOG-HISTORY.md
├── Cargo.lock
├── Cargo.toml
├── LICENSE
├── README.md
└── ROADMAP.md
```

`main.rs` starts the Bevy application. `bevy_app.rs` configures the engine, while the other `bevy_*.rs` modules adapt lifecycle, gameplay, records, combat, console, and interaction flows to the shared presentation layer.

`game.rs` contains the gameplay module façade and core gameplay modules.

`model.rs` contains the core game data structures and world model.

`persistence.rs` handles saving and loading the world and preserves compatibility with older save formats.

`presentation.rs` contains frontend-independent view models, while `input.rs` contains frontend-neutral semantic interaction events.

## Saves

Save files are stored as gzip-compressed JSON using a character-specific filename such as `irondahl_save_Ash Walker.json.gz`. The rebrand changes the desktop data directory and Android application identity, so existing installation data is not discovered automatically. Back up the old desktop data before copying needed files into the new `Irondahl` directory. On Android, export important saves from the previous installation and import them into the new app before uninstalling the old one; Android treats the new application ID as a separate app.

## Building

The project uses Rust, Cargo, and Bevy.

Build the project with:

```sh
cargo build -r
```

Run the game with:

```sh
cargo run -r
```

or run the built release directly:

```sh
./irondahl
```

### Release targets

Official release builds target Android (x86_64, aarch64, armv7), Linux (x86_64, aarch64), macOS (aarch64 / Apple Silicon), and Windows (x86_64, aarch64). Intel macOS (x86_64-apple-darwin) is no longer an official release target. The intended platform scope is desktop plus Android; iOS is not a target. Single-player gameplay and local saves are intended to work fully offline, and updates should remain player-controlled where the distribution platform permits.

Run the test suite with:

```sh
cargo test
```

## Design direction

The detailed product and gameplay direction is maintained in the [design documentation index](docs/design/README.md). This README is an introduction and setup guide, not a second copy of the design principles.

## Versioning

The project follows semantic versioning:

MAJOR.MINOR.PATCH

Development releases remain below `1.0.0` while the core systems and content are still being established.

## License

- Source Code: BUSL 1.1 (`LICENSE`) (converts to Apache License 2.0 on 2030-09-27)
- Game Content (everything under `data/`): CC BY-NC-ND 4.0 (`LICENSE-CONTENT`)
- Names and logos: `TRADEMARKS.md`. Third-party software: `THIRD-PARTY-NOTICES`.
- File-level licensing: `REUSE.toml`.

---

A world to explore, a life to shape, and adventures yet to unfold.
