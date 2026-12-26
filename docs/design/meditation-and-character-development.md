# Meditation and Character Development

> Scope: this document defines meditation as a deliberate character activity and the primary in-world interface for character development. [Character Lives and Inheritance](character-lives-and-inheritance.md) owns progression rules, attributes, skills, ambitions, and life continuity. [Spatial Gameplay](spatial-gameplay.md) owns where the activity is entered and its relationship to ordinary play. Current implementation behavior belongs in system documentation and the roadmap.

## Design intent

Meditation should feel like a meaningful pause in the character's journey: a deliberate opportunity to reflect, develop capabilities, prepare for what lies ahead, and decide how much of the world's time to let pass.

The design takes inspiration from the meditation and character-development experience in **The Witcher 1**, especially its sense that meditation is a proper activity with connected progression and preparation choices. This is inspiration, not a requirement to copy its exact interface, rules, visuals, or feature set.

The current target-time selector is too narrow to represent this experience. Meditation must not be reduced to choosing one of several time labels and receiving a recovery result.

## 1. Place in the gameplay loop

- Meditation is initiated from the spatial pause menu when the character is in a place where the authoritative safety rules permit it.
- It is a deliberate activity, not a mandatory interruption after every encounter, level, or journey.
- It should present a cohesive interface/scene with a clear sense of the character withdrawing from immediate activity. It may use an evocative resting or contemplative presentation, but must remain readable and practical on desktop and Android.
- The player can review available character-development choices and supported preparation from this context without navigating a collection of unrelated generic popups.
- The player can leave meditation without being forced to advance time or spend progression choices that they want to retain.

The existing safe-to-meditate rules remain authoritative until deliberately redesigned. This specification does not permit meditation during an active local threat or in a location that the gameplay rules classify as dangerous.

## 2. Core experience and structure

Meditation should bring several related responsibilities together while keeping each one understandable:

1. **Character development:** review earned progression and make available level-up or growth choices.
2. **Preparation:** review and perform supported preparation activities when their underlying gameplay systems exist.
3. **Time and rest:** choose whether and how far the world clock advances, with clear consequences.
4. **Recovery:** receive only those recovery effects supported by the character's condition, location, and relevant gameplay rules.

These are connected parts of one activity, not a promise that every future subsystem must ship at once. The interface should clearly distinguish available actions from unavailable or not-yet-implemented activities. Do not populate it with empty skill trees, decorative controls, or placeholder mechanics presented as finished features.

## 3. Character development

Character progression remains governed by [Character Lives and Inheritance](character-lives-and-inheritance.md).

- When progression choices are available, meditation should make them visible and provide a clear place to review, compare, and commit them.
- A level-up should represent a meaningful choice, not merely an automatic numerical increase or a transient reward popup.
- Available choices should correspond to implemented attributes, skills, or capabilities. Do not expose unsupported skill categories or large empty progression trees.
- Explain the practical effect of a choice in terms the player can understand. Where an effect is uncertain or context-dependent, communicate that honestly.
- Unspent choices remain available until the player decides to commit them, unless a separately documented rule establishes otherwise.
- Character development must remain character-owned. It must not silently transfer to a successor or become world-persistent knowledge.

Meditation is the presentation and activity context for progression decisions; it does not own progression formulas, experience awards, attribute effects, or inheritance rules.

## 4. Preparation

Meditation may become a natural context for deliberate preparation, following the broad inspiration of The Witcher 1. Preparation must use existing authoritative gameplay systems rather than introducing disconnected minigames or duplicated inventories.

Potential integrations include reviewing and preparing supported consumables, alchemical items, equipment, or other expedition resources. These become available only when their underlying mechanics, costs, content, and persistence rules exist. The interface must not imply that an item has been prepared, replenished, or transformed when no authoritative operation supports it.

Preparation should support adventure and meaningful decisions. It must not grow into a mandatory checklist or continuous-needs-management loop.

## 5. Time progression and world consequences

Time advancement is an important part of meditation, but it is not the whole activity.

- Let the player choose a meaningful time outcome, such as continuing to a chosen part of the day or advancing a deliberate interval. The exact control may be a timeline, time-of-day dial, or another clear presentation; it should not be limited to a row of arbitrary fixed-duration buttons.
- Show the current world time and the expected resulting time before confirmation.
- Make clear that time passes in the authoritative world simulation. Supported NPC schedules, journeys, conditions, events, quests, and other time-dependent systems must advance through their normal world-time contract.
- Do not freeze world consequences merely because the meditation interface is open.
- Respect the existing safety checks at entry and revalidate them when necessary before committing an action that advances time.
- Avoid implying that the player can safely wait through an approaching threat or interrupt a consequential event without a defined rule.

Meditation must use the canonical world-time advancement and event/simulation pipeline. It must not implement a separate clock or bypass simulation scheduling.

## 6. Rest and recovery

Recovery is a supporting benefit, not the sole purpose of meditation.

The current implementation restores health, removes exhaustion, and applies a well-rested condition after advancing time. Those exact effects are implementation details and should not be treated as permanent design guarantees. The redesigned rules should define recovery according to supported character conditions, elapsed time, location safety, and any future rest or resource systems.

Do not add hunger, thirst, fatigue maintenance, or other survival loops merely to make meditation feel substantial. Recovery should be understandable, proportionate, and consistent with the game's focused adventure scope.

## 7. Presentation and interaction

- Give meditation a distinctive, calm presentation that communicates a deliberate break from immediate spatial activity.
- Keep the character and the passage of time central to the experience. A quiet environment, restrained animation, lighting, or ambient audio may reinforce the activity where assets and audio support exist.
- Organize development, preparation, and time controls into a coherent hierarchy. Avoid presenting every possible system at once.
- Make available progression choices visually prominent without turning the screen into a generic spreadsheet or skill-tree catalogue.
- Provide concise explanations, clear costs where applicable, and explicit confirmation for consequential actions.
- Preserve readable typography, touch-sized controls, and equivalent gameplay capability on Android and desktop. Adapt composition rather than shrinking a desktop layout.
- Use Irondahl's established Gothic stonework, dark materials, restrained bronze/gold accents, and crafted visual language. Avoid bright, clean, cartoon-like UI treatments.
- Animation should communicate entering, remaining in, and leaving meditation or the passage of time. It must not add arbitrary delays to ordinary interaction.

## 8. Boundaries

Meditation is not:

- A generic wait button with a decorative background.
- A mandatory daily routine or survival-maintenance system.
- A replacement for the Character Hub, permanent character records, or world simulation.
- A place to expose progression tracks before their gameplay exists.
- A separate simulation clock or a shortcut around world consequences.
- A full crafting, alchemy, inventory-management, or livelihood simulator.

It is a focused character activity that connects reflection, supported preparation, meaningful development, and deliberate time passage.

## 9. Acceptance criteria

- Meditation feels like a cohesive activity rather than a duration selector with a recovery popup.
- The player can review and commit available character-development choices in this context.
- Progression choices are meaningful, supported by implemented mechanics, and consistent with character-life rules.
- Preparation options appear only when backed by authoritative gameplay systems.
- Time advancement communicates its outcome and uses the canonical world-time/simulation pipeline.
- Existing safety rules are respected and checked before consequential time advancement.
- Recovery is secondary, rule-based, and does not introduce an unwanted survival-maintenance loop.
- The activity is readable and usable on desktop and Android without arbitrary interaction delays.
- The player can leave without being forced to advance time or spend available progression choices.

## 10. Relationship to current implementation

The current implementation exposes eight fixed target-time choices and, after a successful safe meditation, advances world time, restores health, removes exhaustion, and applies a well-rested condition. This is a narrow functional baseline, not the intended experience. The target defined here replaces the time-selector-first interaction with a cohesive activity; current implementation status and sequencing remain in the [roadmap](../../ROADMAP.md) and relevant system references.
