# Audio System

## Responsibility

The audio manager is a Bevy presentation adapter. It consumes authoritative lifecycle, combat, threat, and location state, then selects audio presentation. It does not own gameplay rules or alter simulation state.

The ownership boundary is now:

- **Verdandi** owns procedural music, procedural sound generation, the sound mixer, one-shots, keyed loops, fades, and the independent music/effects/ambience buses.
- **Bevy** supplies application audio output through Verdandi's Bevy 0.20 plugin. Irondahl does not create separate Bevy audio players, maintain a parallel cue queue, or implement its own sound mixer.
- **Irondahl** resolves game context, decides when gameplay events should produce audio, owns persistent player preferences, and supplies any future decoded PCM clips to Verdandi.

The integrated dependency is Verdandi **0.10.0** from crates.io and is licensed under Apache-2.0. The plugin exposes one `AudioController` for music, effects, and ambience. Verdandi's procedural generators are engine-independent and do not require recorded sound assets.

## Music context resolution

The manager resolves the current context from existing authoritative state:

| Context | Resolution | Verdandi arrangement |
|---|---|---|
| Title | No active campaign session or lifecycle outside active play | Ethereal, low intensity |
| Exploration | Active campaign in an ordinary location | Ethereal, moderate intensity |
| Settlement | Active campaign in a location using an authored settlement layout ID | Contemplative |
| Danger | Active world threat or a location marked dangerous | Warbound, fast pace |
| Combat | Combat presentation is active, including its result screen | Orchestral, fast pace |

The campaign seed is taken from world-generation metadata, then the geography seed, then the saved game RNG state. The title context uses a stable fallback seed. Context changes request Verdandi preset transitions and set context-specific intensity.

Combat start plays Verdandi's `CombatStart` stinger. Combat results map independently: `Victory` plays `MusicStinger::Victory`, `Defeat` plays `MusicStinger::Defeat`, and `Fled` plays `MusicStinger::Retreat`. The existing context transitions remain unchanged.

## Effects and environmental ambience

Verdandi 0.10.0 supplies Retro and Realistic procedural sound families, including footsteps, impacts, breakage, weapon/equipment handling, object/tool/mechanical actions, wind, and rain. Its `AudioClip`, `AudioController`, and `SoundCategory` APIs provide resident one-shots, keyed loops, fades, and bounded voice management. Environmental acoustics can add distance, occlusion, and room reflections.

Irondahl no longer owns Bevy audio players, direct `AudioSink` routing, or an independent playback engine. It retains only a small context adapter for deciding when its keyed outdoor-wind loop should be active; Verdandi owns loop replacement, playback, fades, voice management, and mixing. Gameplay producers enqueue bounded semantic requests in `AudioEventQueue`; the audio adapter selects Realistic generators and submits prepared PCM through Verdandi. This queue carries gameplay meaning only—it does not implement playback, voice management, or mixing.

Irondahl selects the Realistic family exclusively. Retro generators remain available in Verdandi but are not selected by the game.

Connected cues currently include:
- Distance-paced footsteps selected from the current terrain and biome. Grass, dirt/sand, gravel/rubble, stone, wood bridges, snow, and shallow-water splash profiles are distinguished.
- Weapon draw on combat entry, weapon-contact cues for attacks, block/shield contact, and a body-contact cue when the player takes damage. Victory/retreat sheathing uses the realistic weapon-handling generator.
- A keyed, crossfaded Realistic wind loop while an outdoor spatial location is active. The generated loop is cached per world and fades out when leaving active outdoor exploration.

The current world model does not yet expose dynamic weather. Climate precipitation potential is not actual weather, so Irondahl does not infer rain from it or play rain as though a storm were occurring. Rain playback must wait for an authoritative dynamic-weather state.

Verdandi 0.10.0 provides deterministic continuous environmental profiles for streams, rivers, waterfalls, shorelines, hearths, campfires, caves, woodland, meadows, and settlements, plus a dedicated non-contact weapon-swing generator. Irondahl now selects a restrained area ambience from authoritative active-area environment, biome, and nearby surface-water data: shoreline wash near mapped water, woodland/meadow beds for matching biomes, cave ambience underground, and settlement ambience in authored settlement interiors. The existing seeded wind loop remains separate. Attack actions schedule a fast-slash air-slice cue alongside the existing contact sound; the two cues remain distinct. Fire and campfire profiles are intentionally not selected because the current spatial content model does not identify active fire sources. Stream/river/waterfall distinctions are likewise not inferred from the generic local water classification. Defeat and retreat stingers are mapped from authoritative combat outcomes to Verdandi's distinct MusicStinger variants.

Short one-shot PCM is prepared outside the audio callback. Irondahl retains each generated clip for its playback lifetime, as required by Verdandi's ownership contract. Do not reintroduce direct Bevy audio playback into gameplay systems.

For authored audio in the future, the host remains responsible for loading/decoding source files off the audio callback, constructing Verdandi `AudioClip` values, and retaining their `Arc` ownership while queued or playing. No recorded audio assets or external sample libraries are bundled.

## Application shutdown

Android's Quit action first pauses Verdandi's music transport and mutes the music, effects, and ambience output paths. It then emits Bevy's normal `AppExit` message. The Android Activity is finished only after a follow-up lifecycle system observes that message, allowing Bevy's application runner to stop and release Verdandi's endless `AudioPlayer` source instead of leaving playback active after the task disappears. Keep platform Activity teardown downstream of `AppExit`; gameplay input must not finish the Activity directly.

## Preferences and persistence

Audio preferences are stored separately from campaign saves in `config/audio_settings.json`. Music defaults to 70%; effects and ambience each default to 80%. Values are clamped to 0–100% and adjusted in five-point increments from Options > Audio.

Existing settings files containing only music and SFX values remain valid. The new ambience preference uses the established 80% default when absent. All three values are applied through Verdandi's `AudioBus::{Music, Effects, Ambience}` controls.

## Build environment

Verdandi's Bevy plugin uses Bevy's audio output backend. Linux CI therefore still needs ALSA development headers even though Irondahl no longer owns Bevy one-shot/loop playback. The cache-warmup workflow installs the same native headers as PR validation; this is a platform build prerequisite, not a second audio implementation.
