use crate::model::{Condition, GameState};

/// Advance canonical world time by minutes while retaining the existing two-hour
/// unit used by action costs, conditions, and generated-world evolution.
pub(crate) fn advance_world_minutes(state: &mut GameState, amount: u32) {
    const MINUTES_PER_TIME_POINT: u64 = 120;
    let elapsed =
        u64::from(state.world.minutes_into_time_point.min(119)).saturating_add(u64::from(amount));
    let elapsed_points = u32::try_from(elapsed / MINUTES_PER_TIME_POINT).unwrap_or(u32::MAX);
    state.world.minutes_into_time_point = (elapsed % MINUTES_PER_TIME_POINT) as u8;
    if elapsed_points > 0 {
        advance_time_inner(state, elapsed_points, false);
    }
    if amount > 0 {
        let active_location_id = state.character.location_id;
        let world_minute = crate::game::interactions::absolute_world_minute(&state.world);
        let _ = crate::game::npc_travel::advance_npc_travel(
            state,
            Some(active_location_id),
            world_minute,
        );
    }
}

pub(crate) fn advance_time(state: &mut GameState, amount: u32) {
    advance_time_inner(state, amount, true);
}

fn advance_time_inner(state: &mut GameState, amount: u32, advance_npc_travel: bool) {
    let total = u64::from(state.world.time_points) + u64::from(amount);
    let elapsed_days = u32::try_from(total / 12).unwrap_or(u32::MAX);
    state.world.day = state.world.day.saturating_add(elapsed_days);
    state.world.time_points = (total % 12) as u32;
    for condition in &mut state.character.conditions {
        condition.remaining = condition.remaining.saturating_sub(amount);
    }
    state
        .character
        .conditions
        .retain(|condition| condition.remaining > 0);
    if amount > 0 && state.character.hp <= state.character.max_hp / 3 && state.character.alive {
        add_or_refresh_condition(
            &mut state.character.conditions,
            Condition::new("Wounded", 3, -1),
        );
    }
    if amount > 0 {
        crate::procedural_opportunities::evolve_generated_world(state);
        if advance_npc_travel {
            let active_location_id = state.character.location_id;
            let world_minute = crate::game::interactions::absolute_world_minute(&state.world);
            let _ = crate::game::npc_travel::advance_npc_travel(
                state,
                Some(active_location_id),
                world_minute,
            );
        }
    }
}

pub(crate) fn add_or_refresh_condition(conditions: &mut Vec<Condition>, condition: Condition) {
    if let Some(existing) = conditions
        .iter_mut()
        .find(|current| current.name == condition.name)
    {
        existing.remaining = existing.remaining.max(condition.remaining);
        existing.penalty = condition.penalty;
        existing.bonus = condition.bonus;
    } else {
        conditions.push(condition);
    }
}

pub(crate) fn remove_condition(conditions: &mut Vec<Condition>, name: &str) {
    conditions.retain(|condition| condition.name != name);
}

pub(crate) fn is_night(points: u32) -> bool {
    matches!(points % 12, 0 | 1 | 10 | 11)
}

#[cfg(test)]
#[path = "../../tests/unit/game/state_effects.rs"]
mod tests;
