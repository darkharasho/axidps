//! WvW log rules (plan "Builder choices" item 3).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// Only squad members start a log and count as activity.
    Squad,
    /// Dev flag: any agent counts as squad, until identity exists.
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WvwRules {
    pub trigger: Trigger,
    /// Save only if at least this many squad members were seen during the log.
    pub min_squad: usize,
    /// Save only if the log lasts at least this long.
    pub min_duration_ms: u64,
    /// A log ends after this long without squad activity.
    pub inactive_ms: u64,
    /// Write the condition model's estimated ticks for other players, as EVTC logs carry
    /// arcdps's estimates. Off: the model only runs its self-check against the POV's exact
    /// ticks (design §4). On by default since the 2026-11-27 parity check: off, logs had 0.6% of
    /// arcdps's condition damage; on, 85-90%.
    pub condi_write: bool,
    /// After the squad leaves combat, a fight waits this long for it to come back before it
    /// ends; 0 ends at once, as arcdps does.
    pub regroup_ms: u64,
    /// On WvW maps, save a log only if the squad fought at least this many enemy players in it
    /// (hit them or was hit by them, pets included); 0 saves it whatever it fought.
    pub min_enemies: usize,
    /// On WvW maps, a fight ends this long after the squad last hit or was hit by an enemy
    /// player, at that hit, even while squad members are still in combat with guards or
    /// siege; 0 leaves it to the squad leaving combat.
    pub enemy_gap_ms: u64,
}

impl Default for WvwRules {
    fn default() -> Self {
        Self {
            trigger: Trigger::Squad,
            min_squad: 5,
            min_duration_ms: 10_000,
            inactive_ms: 20_000,
            condi_write: true,
            regroup_ms: 5_000,
            min_enemies: 0,
            enemy_gap_ms: 30_000,
        }
    }
}

/// How long a fight waits for the squad to come back, from the overlay's ui.json
/// (`{"core": {"regroup_s": 5}}`, whole seconds 0-30): missing or not a number, 5 s; clamped.
pub fn regroup_ms_from_ui_json(v: &serde_json::Value) -> u64 {
    match v["core"]["regroup_s"].as_f64() {
        Some(s) if s.is_finite() => (s.clamp(0.0, 30.0).round() as u64) * 1000,
        _ => WvwRules::default().regroup_ms,
    }
}

/// Fewest enemy players a WvW fight needs for its log to be saved, from the overlay's ui.json
/// (`{"core": {"min_enemies": 10}}`, 0-50): missing or not a number, 0 (off); clamped.
pub fn min_enemies_from_ui_json(v: &serde_json::Value) -> usize {
    match v["core"]["min_enemies"].as_f64() {
        Some(n) if n.is_finite() => n.clamp(0.0, 50.0).round() as usize,
        _ => WvwRules::default().min_enemies,
    }
}

/// How long after the last enemy-player hit a WvW fight ends, from the overlay's ui.json
/// (`{"core": {"enemy_gap_s": 30}}`, whole seconds 0-120, 0 off): missing or not a number,
/// 30 s; clamped. 30 s split a 40-man evening where arcdps did; 20 s also split one fight at
/// a 22 s lull.
pub fn enemy_gap_ms_from_ui_json(v: &serde_json::Value) -> u64 {
    match v["core"]["enemy_gap_s"].as_f64() {
        Some(s) if s.is_finite() => (s.clamp(0.0, 120.0).round() as u64) * 1000,
        _ => WvwRules::default().enemy_gap_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regroup_ms_from_ui_json_clamps() {
        use serde_json::json;
        let ms = |s: serde_json::Value| regroup_ms_from_ui_json(&json!({"core": {"regroup_s": s}}));
        assert_eq!(regroup_ms_from_ui_json(&json!({})), 5000);
        assert_eq!(ms(json!(0)), 0);
        assert_eq!(ms(json!(12)), 12_000);
        assert_eq!(ms(json!(999)), 30_000);
        assert_eq!(ms(json!(-3)), 0);
        assert_eq!(ms(json!("7")), 5000);
        assert_eq!(ms(json!(2.6)), 3000);
    }

    #[test]
    fn min_enemies_from_ui_json_clamps() {
        use serde_json::json;
        let n = |x: serde_json::Value| min_enemies_from_ui_json(&json!({"core": {"min_enemies": x}}));
        assert_eq!(min_enemies_from_ui_json(&json!({})), 0);
        assert_eq!(WvwRules::default().min_enemies, 0, "off by default: today's logs");
        assert_eq!(n(json!(0)), 0);
        assert_eq!(n(json!(10)), 10);
        assert_eq!(n(json!(999)), 50);
        assert_eq!(n(json!(-3)), 0);
        assert_eq!(n(json!("7")), 0);
        assert_eq!(n(json!(2.6)), 3);
    }

    #[test]
    fn enemy_gap_ms_from_ui_json_clamps() {
        use serde_json::json;
        let ms = |x: serde_json::Value| enemy_gap_ms_from_ui_json(&json!({"core": {"enemy_gap_s": x}}));
        assert_eq!(enemy_gap_ms_from_ui_json(&json!({})), 30_000, "on by default");
        assert_eq!(ms(json!(0)), 0);
        assert_eq!(ms(json!(30)), 30_000);
        assert_eq!(ms(json!(999)), 120_000);
        assert_eq!(ms(json!(-3)), 0);
        assert_eq!(ms(json!("7")), 30_000);
        assert_eq!(ms(json!(14.6)), 15_000);
    }

    /// Logs carry the condition model's estimates for other players by default, as EVTC logs
    /// carry arcdps's: without them a log has none of their condition damage.
    #[test]
    fn condition_estimates_are_written_by_default() {
        assert!(WvwRules::default().condi_write);
    }
}
