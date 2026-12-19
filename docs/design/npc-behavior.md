# NPC Behaviour, Perception, and Navigation

This specification defines the shared behavioural foundations for NPCs and other autonomous actors. It complements the world simulation, procedural content, social systems, spatial exploration, and combat specifications; it does not replace their domain-specific rules.

## Goal

Create inhabitants who behave as distinct, understandable individuals within a persistent world. NPCs should act from their own capabilities, needs, goals, relationships, knowledge, and circumstances rather than merely waiting for player interaction or following scripts.

Believability does not require perfect intelligence or a full continuous simulation for every entity. It requires coherent decisions, limited knowledge, consistent tendencies, appropriate mistakes, and continuity when the player leaves.

## 1. Separate behavioural dimensions

An NPC's behaviour should be shaped by distinct dimensions rather than one generic intelligence or personality score:

- **Personality:** relatively stable tendencies such as courage, aggression, caution, patience, curiosity, sociability, greed, ambition, discipline, and cooperativeness.
- **Capabilities:** skills, knowledge, physical attributes, equipment, health, and other factors determining what the NPC can actually do.
- **Motivation and goals:** current needs, ambitions, priorities, fears, plans, and intended outcomes.
- **Relationships and commitments:** target-specific loyalty and trust, affiliations, agreements, obligations, friendships, rivalries, and authority.
- **Knowledge and beliefs:** what the NPC has perceived, learned, been told, remembers, or inferred, including uncertainty and possible error.
- **Circumstances:** location, time, environmental conditions, immediate threats, available resources, injuries, orders, and competing demands.

These dimensions must remain distinguishable. A skilled character need not be courageous; an aggressive character need not be competent; a loyal subordinate need not agree with every order. Personality influences decisions but does not dictate them. Circumstances and stronger commitments can override a usual tendency.

## 2. Data-driven behavioural profiles

Use reusable, data-driven profiles and composable traits rather than a separate AI implementation for every personality.

A profile may provide defaults and inherit from a broader archetype, while an individual can override selected values or add authored characteristics. Procedurally generated profiles should use deterministic inputs and contextual constraints so that individuals remain stable across regeneration, save/load, and inheritance.

Traits should influence concrete decision weights, thresholds, preferred approaches, risk tolerance, and reactions. They must not become decorative labels that only affect dialogue. Conversely, do not expose every internal parameter as a player-facing statistic.

Avoid reducing personality to a handful of rigid classes. Two guards can share a profession and training while differing in caution, initiative, discipline, or willingness to protect others.

Personality should be stable enough to establish recognizable tendencies, but may evolve through consequential experiences where the relevant system supports such change. Temporary emotional states, injuries, stress, fear, and current motivation must not be confused with permanent personality.

## 3. Perception, knowledge, and imperfect information

NPCs do not possess omniscient access to authoritative world state. Each actor acts on information available to them through plausible channels:

- Direct perception, including sight, hearing, and other supported senses.
- Witnessing an event or examining its physical evidence.
- Conversations, reports, orders, rumours, and other information channels.
- Previous experiences and stored memories.
- Reasonable inferences from known facts and circumstances.

Information may be incomplete, delayed, mistaken, biased, or outdated. A report should retain enough provenance and confidence to distinguish direct observation from hearsay or inference where that distinction affects decisions.

Separate authoritative world facts from each NPC's knowledge of those facts. The world may know that a route is blocked while a distant traveller still believes it is open. NPCs should not react to hidden player actions or remote events unless information reaches them through a plausible mechanism.

Perception must be bounded by the environment and the actor's actual capabilities. Three-dimensional occlusion, distance, elevation, line of sight, audibility, attention, weather, lighting, and other relevant factors may affect detection as their supporting systems become available. Do not require a physically exhaustive sensory simulation before the basic knowledge boundary is useful.

## 4. Memory and continuity

Memory should preserve experiences that can meaningfully influence future behaviour: witnessed events, important conversations, promises, betrayals, injuries, threats, discoveries, assignments, and consequential outcomes.

Not every observation requires permanent storage. Use relevance, importance, recency, and domain-specific retention rules to keep memory bounded. Summaries or aggregate records may replace low-value detail when they preserve the consequences the game promises.

Memory must have a clear owner and persistence scope. Personal knowledge and relationships may follow character-specific inheritance rules; world history, public events, and lasting physical consequences remain world-persistent. A successor must not automatically inherit another character's private knowledge merely because they inherit the same world.

NPCs should not forget consequential commitments or identity when moving between detailed, aggregate, and deferred simulation. If an implementation cannot preserve a detail at every fidelity level, it must preserve the outcome and any information needed for later decisions.

## 5. Decision-making and action selection

NPC decision-making should select plausible actions from current goals, available information, capabilities, commitments, and circumstances.

A decision process should, as appropriate:

1. Establish the actor's current needs, goals, obligations, and active commitments.
2. Determine which facts the actor knows and how reliable or current they are.
3. Identify feasible actions using capabilities, resources, authority, and environmental constraints.
4. Evaluate likely outcomes, risks, rewards, urgency, and conflicts with other priorities.
5. Select an action consistent with the actor's tendencies and circumstances.
6. Execute, monitor, and revise the action when important conditions change.

The architecture may combine utility scoring, priorities, state machines, planning, authored rules, or other suitable methods. No single algorithm is mandated. The chosen method must remain inspectable, deterministic where required, testable, and appropriate to the scale of the decision.

NPCs should make understandable mistakes. Imperfect perception, limited attention, delayed reactions, poor judgement, conflicting goals, fear, and insufficient capability can produce failure without resorting to arbitrary randomness. Avoid perfect reaction, perfect aim, universal tactical knowledge, and instant adaptation unless a particular creature or supernatural ability justifies it.

An NPC's response should reflect reaction time and attention. A character already occupied, distracted, surprised, exhausted, or unaware should not respond as though they had perfect and immediate knowledge.

### Knowledge claims and testimony

An NPC's knowledge may be expressed as an identifiable claim rather than an unstructured memory string. A claim records what is asserted, the subject it addresses, and the source's stated basis: direct observation, hearsay, or personal inference. Hearsay retains its attribution. These labels describe provenance, not truth or a universal reliability score.

Claims with the same stable subject ID address the same question and can be compared in the character's Casebook. Different claims may conflict; collecting them does not resolve the conflict, alter authoritative world facts, or mark one account as correct. Manual deductions may explicitly require one or more claim IDs alongside physical evidence and earlier conclusions. This lets the player record a reasoned interpretation only after acquiring the relevant accounts and findings; it does not turn an authored claim into an authoritative fact. Physical evidence, further conversations, and manually recorded deductions remain separate sources of understanding.

NPC-held claims persist with their source and are transferred only through a defined communication event. The current local slice schedules at most one exchange per NPC per in-game hour while active exploration time advances. A pair must be represented by NPC placements on the active local map, within four Manhattan tiles, with unobstructed line of sight. The event transfers at most one deterministically selected unreceived claim in each direction. Faction membership, same-location presence, or proximity without a valid local communication opportunity does not share knowledge. This is a bounded local conversation model, not a general social simulation or cross-location rumor network.

A transmitted claim keeps its stable ID and revision, records the immediate NPC who passed it on, and retains the original basis/attribution as provenance. A recipient treats the immediate transmission as hearsay; retellings do not upgrade certainty. Higher revisions supersede an NPC's older copy and are appended to a character's Casebook as corrections, preserving the earlier record. Authored claims may be marked as deliberately deceptive; this intent is simulation metadata, never a player-facing truth label. A deceptive claim can spread like any other assertion and is not automatically exposed as false. Conflicting accounts and corrections remain evidence for the player to evaluate; neither propagation nor repetition changes authoritative world facts.

NPC-to-NPC exchanges occur only during active local exploration and are bounded by the current local map. They do not run while the player is elsewhere, during paused/menu/overlay time, or through global faction broadcasts. The receiving character still has to explicitly ask an NPC to acquire that NPC's current account. Collected Casebook revisions remain character-specific and are not inherited by successors.

## 6. Navigation and tactical awareness

Navigation is more than selecting a shortest path. Actors navigate the authoritative continuous 3D spatial world and should use the environment in ways appropriate to their goals and capabilities. A named location, region boundary, or chunk boundary is not inherently a movement transition.

The navigation foundation should support, as relevant:

- Reachability and valid movement through authoritative 3D geometry and traversable surfaces.
- Actor-specific movement capabilities such as grounded locomotion, climbing, jumping, swimming, or flight where supported.
- Alternative routes, obstacles, doors, passages, elevation changes, and environmental hazards.
- Cover, concealment, visibility, and defensible positions.
- Approach distance, line of sight, escape routes, and safe retreat.
- Flanking, group spacing, chokepoints, and other tactical opportunities.
- Movement constraints arising from actor size, equipment, injury, or movement capability.

Do not require every actor to evaluate every tactical feature. Expose environmental affordances through reusable queries or annotations and let the decision system consider only those relevant to its role and current goal.

The navigation implementation must respect authoritative 3D geometry, physical connections, actor movement capabilities, and relevant world state. A tactical preference cannot authorize movement through blocked geometry, closed or locked doors, unavailable infrastructure, or a route the actor cannot physically traverse. The travel graph may inform route knowledge and journey planning, but it does not replace local 3D pathfinding or prove physical reachability.

A navigation mesh is one possible representation for larger spaces, not a decision already made or a universal requirement. Heightfield, mesh, volumetric, and modular geometry may need different internal navigation representations behind common traversal queries. Choose implementations according to the environment, actor capabilities, and measured needs.

## 7. Group behaviour and communication

Groups should coordinate through plausible information, shared goals, roles, authority, and communication. Membership alone does not create perfect coordination or shared knowledge.

Depending on capability and circumstances, group members may follow orders, share observations, protect allies, maintain formation, pursue separate tasks, disagree, hesitate, or abandon the group. Leaders should delegate outcomes rather than require micromanagement of every movement and action.

Communication has constraints: distance, visibility, audibility, available channels, authority, trust, and time. A group member who cannot receive an order should not act as though they did. Shared knowledge should be an explicit result of communication or another defined mechanism.

Group coordination should reuse the social influence and organization model. Combat-specific tactics belong to the combat system, while this specification defines the general behavioural contract.

## 8. Companions and shared lives

Companions are autonomous characters who travel and act alongside the player; they are not equipment slots or permanently obedient extensions of the player. Their participation is voluntary and contextual. A companion's willingness to join, remain, assist, or take a particular risk depends on their goals, personality, capabilities, relationships, commitments, knowledge, and circumstances.

Companions retain lives and priorities beyond the player's immediate needs:

- They have personal ambitions, responsibilities, histories, and relationships that continue to matter while travelling with the player and, where simulation fidelity permits, when apart.
- They may offer advice, express disagreement, refuse an action, pursue another priority, or leave when their circumstances and commitments justify it. Disagreement alone does not imply disloyalty or cause automatic departure.
- Shared travel and events can strengthen or damage trust, loyalty, friendship, rivalry, and other relationships. Cooperation should emerge from the individuals involved, not from a universal assumption that the group always agrees.
- Companions can form and maintain relationships with one another and with other NPCs independently of the player. These may include friendship, rivalry, romance, resentment, and conflict where supported by character and social systems.
- Their personal ambitions and unresolved circumstances may produce personal adventures or requests for help. Such stories belong to the companion; the player may participate, decline, be absent, or return after circumstances have changed.
- Personal stories should not be mandatory side quests or exist solely to reward the player. A companion may pursue, change, resolve, or fail to achieve a goal without the player's direct involvement when the world and the character's capabilities make that outcome plausible.

Companion relationships and personal developments should persist according to their actual scope. A relationship between two companions does not depend on the player witnessing it, and a companion's personal knowledge is not automatically shared with the whole group. Significant relationships and personal arcs warrant deeper continuity; incidental social interactions can use lighter-weight state.

Companion behaviour reuses the shared NPC, relationship, group, and simulation systems. Do not create a separate companion-only personality, relationship, or world-simulation model. Detailed loyalty, trust, agreements, and membership semantics belong to [Social Influence and Organizations](social-influence-and-organizations.md); player-facing adventure structure belongs to [Narrative Direction](narrative-direction.md).

## 9. Simulation fidelity and off-screen behaviour

Apply the world simulation's relevance-based fidelity model to NPCs:

- **High detail:** nearby or consequential actors receive the perception, decisions, movement, and action resolution required by the active situation.
- **Reduced detail:** regional actors may update less frequently or use simplified movement and goal progress.
- **Aggregate or deferred:** distant routine activity may resolve through scheduled or aggregate outcomes when intermediate actions do not matter to the player-facing result.

These are not rigid distance bands. An off-screen leader making a consequential decision may need detailed resolution; a nearby background inhabitant may need only a lightweight state update.

Fidelity changes must preserve stable identity, goals, commitments, relationships, knowledge that matters, and consequential outcomes. Catch-up must be bounded, deterministic where required, and idempotent. It must not silently create impossible travel, duplicate rewards, erase obligations, or rewrite established history.

## 10. Integration boundaries

- **World simulation** owns authoritative time, persistence, scheduling, and the rules for detailed, aggregate, and deferred updates.
- **Enpicieus** coordinates eligible world activity and opportunities at world scale; it does not replace individual NPC decision-making or authoritatively dictate every actor's actions.
- **Social influence and organizations** own relationship semantics, agreements, authority, recruitment, assignments, and group membership.
- **Procedural content generation** creates contextually appropriate initial profiles, roles, relationships, and opportunities with stable identities.
- **Spatial exploration** owns authoritative local topology and movement constraints; navigation consumes those rules.
- **Combat** owns encounter-specific tactical decisions, attack timing, target selection, and combat resolution while reusing NPC personality, perception, capabilities, and morale where appropriate.

These boundaries are responsibilities, not a mandate to create separate Rust crates or introduce premature abstractions.

### Current local encounter implementation

The first autonomous behaviour slice applies only to campaign-authored persistent spatial encounters. A profile may specify stationary or roaming movement, a bounded detection radius, a local roaming leash, and an in-game action interval. The selected profile is snapshotted onto the persistent encounter record. Roaming actors make deterministic, one-step decisions in the active area and receive coarse world-time decisions while their materialized areas are inactive. They use door-aware local line of sight to detect the player and can pursue a witnessed passage crossing through authored connections between already-materialized areas of the same location.

The bounded knowledge implementation records direct visual witnesses of successful local encounter defeats, supports authored NPC claims, and now propagates those claims through scheduled local conversations. Witnesses require a stable NPC placement within eight Manhattan tiles of the encounter and unobstructed, door-aware line of sight. Their observations persist on the NPC with event/location identity and absolute world minute. NPC-to-NPC claim exchange uses the active local map, a four-tile speaking range, clear line of sight, hourly scheduling, per-actor cooldowns, stable claim IDs, and revision-aware updates. Authored higher revisions correct earlier accounts; deliberately deceptive claims may be authored and propagated without being identified to the player. The player still explicitly collects current NPC accounts into the current character's Casebook, with immediate and original attribution retained. This does not add cross-location rumor propagation, faction-wide knowledge, general NPC memory/reaction simulation, or automatic truth resolution.

The local encounter implementation is intentionally not the generic NPC system described by this document. It does not model personality, competence, social motivations, group orders, reports from unrelated events, reactions by unrelated NPCs, automatic respawn, or general off-screen fidelity tiers. Defeated encounter records are terminal by default and retain their spawn-group reservation. Materialized inactive areas receive coarse world-time simulation: at most eight areas and 32 due encounter decisions per area are processed per world minute, using deterministic rotating schedules. When a roaming encounter can see the player cross an authored `SpatialAreaConnection`, it persists the destination area and endpoint, then follows the directed graph through already-materialized areas of the same location. It pathfinds to each local passage, transfers the same persistent record, searches the last-known destination, and returns to its original home area when a route exists. Unloaded actors cannot perceive the player, and missed decisions are never replayed. Unmaterialized blueprints are not generated by background simulation. Do not extend encounter-specific state into a competing general-purpose AI architecture.

### Current autonomous world-route travel slice

Ordinary NPCs now make coarse independent travel decisions from persistent individual state and current world circumstances; this is not an authored schedule. Their initial home is the location where their travel state is first initialized. A dangerous current location produces a safety-seeking goal that considers only safe connected destinations. Otherwise, stable per-NPC preferences score reachable exploratory destinations using route time, destination danger, and recent backtracking. After a deterministic short run of journeys, an NPC selects a shortest-time directed route back toward home. The same rules are reconsidered after each arrival, so the next destination is not pre-authored.

Travel uses existing world-route direction and infrastructure availability, and its duration comes from the same persisted geography estimate used by player travel. A journey persists its route, destination, arrival minute, and source placement. Departure removes the NPC from local actor placement; arrival updates its narrative location and assigns it to the destination's existing default area blueprint. Background travel does not generate or materialize areas. The rotating scheduler is invoked by canonical world-time advancement and processes at most 32 due NPC decisions per update. Continuous spatial time therefore evaluates it as the clock advances; large time skips resolve once without replaying missed decisions. It does not start journeys for actors in the player's active narrative location. Existing NPC records receive default travel state without a save-envelope migration.

This is a deliberately narrow first travel decision model, not the complete personality, needs, commitments, relationship, group, or perception system described above. It does not move corpses or simulate detailed local locomotion while an NPC is in transit. The next NPC behaviour work should build on this shared travel state rather than introduce a second movement registry.

## 11. Validation requirements

Tests and reproducible scenarios should cover:

- Personality differences producing distinct but plausible decisions under identical circumstances.
- Competence, personality, motivation, and temporary state remaining independent.
- NPCs reacting only to information they could plausibly know.
- Delayed, unreliable, or contradictory reports producing understandable uncertainty.
- Reaction delays and attention constraints preventing perfect responses.
- Navigation respecting blocked geometry, doors, routes, and actor capabilities.
- Group communication and orders respecting reachability and authority.
- Companions retaining independent goals and commitments while participating in a group.
- Disagreement remaining distinct from disloyalty, with cooperation and departure arising from character and circumstances.
- Companion relationships and personal developments changing independently of the player's direct involvement where supported.
- Companion personal stories remaining optional and adapting to absence, changed circumstances, or unavailable characters.
- Save/load, re-entry, and fidelity transitions preserving identity and consequential state.
- Deterministic generation and decision outcomes where stable inputs are required.
- Bounded work for large populations and deferred catch-up.

Tests must validate behavioural invariants and meaningful outcomes, not merely assert that an AI action was produced. Do not weaken expected behaviour to make a failing scenario pass.

## Non-goals

- No requirement for every NPC to run a full planner or continuous simulation.
- No universal personality taxonomy or fixed list of traits.
- No omniscient NPC knowledge or perfect tactical responses.
- No commitment to a particular AI algorithm, navigation-mesh technology, or crate architecture.
- No runtime language model or external AI service requirement.
- No replacement of authored characters, quests, or encounter design with generic procedural behaviour.
