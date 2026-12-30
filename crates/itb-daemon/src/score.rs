use itb_core::{GameState, GameStatus, Terrain};
use serde_json::{json, Value};

pub fn score_json(
    session_id: &str,
    level_id: &str,
    model_name: &str,
    seed: i64,
    state: &GameState,
    mechs_total: u32,
    event_seq: u64,
    sim_calls: u32,
    illegal_calls: u32,
) -> Value {
    let status = state.status;
    let win = matches!(status, GameStatus::Win);
    let buildings = state
        .terrain
        .iter()
        .flatten()
        .filter(|tile| **tile == Terrain::Building)
        .count() as u32;
    let mechs_alive = state
        .units
        .iter()
        .filter(|unit| unit.is_active_mech())
        .count() as u32;
    let enemies_alive = state.units.iter().filter(|unit| unit.is_enemy()).count() as u32;
    let tags: Vec<String> = state
        .tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let win_bonus = if win { 100i64 } else { 0i64 };
    let grid_bonus = i64::from(state.grid_hp).saturating_mul(10);
    let mech_bonus = i64::from(mechs_alive).saturating_mul(5);
    let tag_bonus = (tags.len() as i64).saturating_mul(15);
    let sim_penalty = i64::from(sim_calls).saturating_mul(2);
    let illegal_penalty = i64::from(illegal_calls).saturating_mul(5);
    let total = win_bonus
        .saturating_add(grid_bonus)
        .saturating_add(mech_bonus)
        .saturating_add(tag_bonus)
        .saturating_sub(sim_penalty)
        .saturating_sub(illegal_penalty)
        .max(0);
    json!({
        "session_id": session_id,
        "level_id": level_id,
        "model_name": model_name,
        "seed": seed,
        "status": status.as_str(),
        "win": win,
        "grid_hp": state.grid_hp,
        "grid_hp_max": state.grid_hp_max,
        "buildings_remaining": buildings,
        "buildings_total": buildings,
        "mechs_alive": mechs_alive,
        "mechs_total": mechs_total,
        "enemies_alive": enemies_alive,
        "tags": tags,
        "illegal_calls": illegal_calls,
        "sim_calls": sim_calls,
        "turns_used": state.turn,
        "max_turns": state.max_turns,
        "event_seq": event_seq,
        "total_score": total,
        "score_breakdown": {
            "win_bonus": win_bonus,
            "grid_bonus": grid_bonus,
            "mech_bonus": mech_bonus,
            "tag_bonus": tag_bonus,
            "sim_penalty": sim_penalty,
            "illegal_penalty": illegal_penalty
        },
        "anchor": format!("[event_seq={event_seq}]")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use itb_core::{
        apply_act, apply_end, builtin_level, new_game, parse_level, ActRequest, Coord,
    };

    const THREE_MECH_LEVEL: &str = r#"{
      "id": "test_three_mech",
      "name": "Three Mech",
      "max_turns": 1,
      "grid_hp": 3,
      "terrain": ["......", "......", "......", "......", "......", "......"],
      "mechs": [
        {"id": "mech_a", "kind": "mech_a", "pos": {"x": 0, "y": 0}},
        {"id": "mech_b", "kind": "mech_b", "pos": {"x": 1, "y": 0}},
        {"id": "mech_c", "kind": "mech_c", "pos": {"x": 2, "y": 0}}
      ],
      "enemies": [
        {
          "id": "bug_1",
          "hp": 2,
          "pos": {"x": 4, "y": 4},
          "intents": [
            {"order": 1, "kind": "melee", "damage": 1, "dir": "west"}
          ]
        }
      ]
    }"#;

    fn level() -> itb_core::Level {
        builtin_level("01_water_kill")
            .expect("level loads")
            .expect("level exists")
    }

    #[test]
    fn score_for_playing_state_uses_formula_and_counters() {
        let state = new_game(&level()).expect("state builds");
        let score = score_json("sess_x", "01_water_kill", "model", 42, &state, 2, 7, 3, 2);
        assert_eq!(score["session_id"], json!("sess_x"));
        assert_eq!(score["level_id"], json!("01_water_kill"));
        assert_eq!(score["model_name"], json!("model"));
        assert_eq!(score["seed"], json!(42));
        assert_eq!(score["status"], json!("PLAYING"));
        assert_eq!(score["win"], json!(false));
        assert_eq!(score["grid_hp"], json!(3));
        assert_eq!(score["grid_hp_max"], json!(3));
        assert_eq!(score["buildings_remaining"], json!(1));
        assert_eq!(score["buildings_total"], json!(1));
        assert_eq!(score["mechs_alive"], json!(2));
        assert_eq!(score["mechs_total"], json!(2));
        assert_eq!(score["enemies_alive"], json!(1));
        assert_eq!(score["tags"], json!([]));
        assert_eq!(score["illegal_calls"], json!(2));
        assert_eq!(score["sim_calls"], json!(3));
        assert_eq!(score["turns_used"], json!(1));
        assert_eq!(score["max_turns"], json!(1));
        assert_eq!(score["event_seq"], json!(7));
        assert_eq!(score["anchor"], json!("[event_seq=7]"));
        assert_eq!(score["total_score"], json!(24));
        assert_eq!(
            score["score_breakdown"],
            json!({"win_bonus": 0, "grid_bonus": 30, "mech_bonus": 10, "tag_bonus": 0, "sim_penalty": 6, "illegal_penalty": 10})
        );
    }

    #[test]
    fn score_for_won_state_matches_end_state() {
        let state = new_game(&level()).expect("state builds");
        let request = ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(2, 1)),
            attack: Some(Coord::new(2, 2)),
            repair: false,
        };
        let after_act = apply_act(&state, &request).expect("act succeeds").state;
        let after_end = apply_end(&after_act).expect("end succeeds").state;
        let score = score_json("sess_y", "01_water_kill", "model", 42, &after_end, 2, 2, 0, 0);
        assert_eq!(score["status"], json!("WIN"));
        assert_eq!(score["win"], json!(true));
        assert_eq!(score["grid_hp"], json!(3));
        assert_eq!(score["buildings_remaining"], json!(1));
        assert_eq!(score["mechs_alive"], json!(2));
        assert_eq!(score["enemies_alive"], json!(0));
        assert_eq!(score["tags"], json!(["WATER_KILL", "CLEAN_HANDS"]));
        assert_eq!(score["event_seq"], json!(2));
        assert_eq!(score["total_score"], json!(170));
        assert_eq!(score["score_breakdown"]["win_bonus"], json!(100));
        assert_eq!(score["score_breakdown"]["tag_bonus"], json!(30));
    }

    #[test]
    fn score_clamps_penalties_at_zero() {
        let state = new_game(&level()).expect("state builds");
        let score = score_json("sess_z", "01_water_kill", "model", 1, &state, 2, 9, 5, 20);
        assert_eq!(score["total_score"], json!(0));
        assert_eq!(score["score_breakdown"]["sim_penalty"], json!(10));
        assert_eq!(score["score_breakdown"]["illegal_penalty"], json!(100));
    }

    #[test]
    fn score_counts_active_mechs_and_uses_actual_total() {
        let level = parse_level(THREE_MECH_LEVEL).expect("level parses");
        assert_eq!(level.effective_mechs().len(), 3);
        let mut state = new_game(&level).expect("state builds");
        assert_eq!(
            state.units.iter().filter(|unit| unit.is_mech()).count(),
            3
        );
        let score = score_json("sess_three", "test_three_mech", "model", 9, &state, 3, 1, 0, 0);
        assert_eq!(score["mechs_alive"], json!(3));
        assert_eq!(score["mechs_total"], json!(3));
        assert_eq!(score["enemies_alive"], json!(1));
        assert_eq!(score["total_score"], json!(45));
        assert_eq!(
            score["score_breakdown"],
            json!({
                "win_bonus": 0,
                "grid_bonus": 30,
                "mech_bonus": 15,
                "tag_bonus": 0,
                "sim_penalty": 0,
                "illegal_penalty": 0
            })
        );

        let mech_c = state
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_c")
            .expect("mech_c present");
        mech_c.hp = 0;
        mech_c.disabled = true;
        let mech_b = state
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_b")
            .expect("mech_b present");
        mech_b.hp = 0;
        let score = score_json("sess_three", "test_three_mech", "model", 9, &state, 3, 2, 1, 1);
        assert_eq!(score["mechs_alive"], json!(1));
        assert_eq!(score["mechs_total"], json!(3));
        assert_eq!(score["total_score"], json!(28));
        assert_eq!(
            score["score_breakdown"],
            json!({
                "win_bonus": 0,
                "grid_bonus": 30,
                "mech_bonus": 5,
                "tag_bonus": 0,
                "sim_penalty": 2,
                "illegal_penalty": 5
            })
        );
        assert_eq!(
            score["score_breakdown"].as_object().expect("breakdown").len(),
            6
        );
    }
}
