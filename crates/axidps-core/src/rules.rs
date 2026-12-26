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
    /// Which game modes save logs: a fight in a mode switched off still shows in the meter.
    pub save: LogModes,
}

/// The kind of play a fight was in, by its map: it picks whether its log is saved
/// ([`LogModes`]) and, with folders per mode, which folder it goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameMode {
    /// WvW maps, Armistice Bastion included.
    Wvw,
    /// Everything that is neither: boss fights, open world, the Heart of the Mists lobby.
    Pve,
    /// A PvP match.
    Pvp,
}

impl GameMode {
    pub const ALL: [GameMode; 3] = [GameMode::Wvw, GameMode::Pve, GameMode::Pvp];

    /// The game mode of a fight on a map of `(map_type, map_id)` (`None`: no map seen, PvE).
    pub fn of_map(map: Option<(u32, u32)>) -> GameMode {
        match map {
            Some((t, _)) if crate::live::counts_as_wvw(t) => GameMode::Wvw,
            Some((t, id)) if crate::names::is_pvp_match(t, id) => GameMode::Pvp,
            _ => GameMode::Pve,
        }
    }

    /// The name of this mode's folder when logs are kept in a folder per mode.
    pub fn folder(self) -> &'static str {
        match self {
            GameMode::Wvw => "WvW",
            GameMode::Pve => "PvE",
            GameMode::Pvp => "PvP",
        }
    }
}

/// Which game modes save logs; all of them by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogModes {
    pub wvw: bool,
    pub pve: bool,
    pub pvp: bool,
}

impl Default for LogModes {
    fn default() -> Self {
        Self {
            wvw: true,
            pve: true,
            pvp: true,
        }
    }
}

impl LogModes {
    /// Whether a fight in `mode` saves its log.
    pub fn saves(self, mode: GameMode) -> bool {
        match mode {
            GameMode::Wvw => self.wvw,
            GameMode::Pve => self.pve,
            GameMode::Pvp => self.pvp,
        }
    }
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
            save: LogModes::default(),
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

/// Which game modes save logs, from the overlay's ui.json (`{"core": {"log_wvw": false}}`,
/// likewise `log_pve` and `log_pvp`): a missing or non-boolean key is on.
pub fn log_modes_from_ui_json(v: &serde_json::Value) -> LogModes {
    let on = |k: &str| v["core"][k].as_bool().unwrap_or(true);
    LogModes {
        wvw: on("log_wvw"),
        pve: on("log_pve"),
        pvp: on("log_pvp"),
    }
}

/// Whether logs go in a folder per game mode, from the overlay's ui.json
/// (`{"core": {"log_mode_folders": true}}`): off unless `true`.
pub fn mode_folders_from_ui_json(v: &serde_json::Value) -> bool {
    v["core"]["log_mode_folders"].as_bool() == Some(true)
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

    #[test]
    fn log_modes_default_on_and_read_each_key() {
        use serde_json::json;
        assert_eq!(log_modes_from_ui_json(&json!({})), LogModes::default());
        assert_eq!(
            log_modes_from_ui_json(&json!({"core": {"log_pve": false, "log_pvp": "no"}})),
            LogModes {
                wvw: true,
                pve: false,
                pvp: true
            }
        );
        assert!(!mode_folders_from_ui_json(&json!({})));
        assert!(!mode_folders_from_ui_json(&json!({"core": {"log_mode_folders": 1}})));
        assert!(mode_folders_from_ui_json(&json!({"core": {"log_mode_folders": true}})));
    }

    #[test]
    fn game_mode_of_map() {
        // A WvW map, Armistice Bastion, a PvP match, the Heart of the Mists, a raid, no map.
        assert_eq!(GameMode::of_map(Some((9, 38))), GameMode::Wvw);
        assert_eq!(GameMode::of_map(Some((18, 1315))), GameMode::Wvw);
        assert_eq!(GameMode::of_map(Some((2, 549))), GameMode::Pvp);
        assert_eq!(GameMode::of_map(Some((2, 350))), GameMode::Pve);
        assert_eq!(GameMode::of_map(Some((4, 1062))), GameMode::Pve);
        assert_eq!(GameMode::of_map(None), GameMode::Pve);
    }

    /// Logs carry the condition model's estimates for other players by default, as EVTC logs
    /// carry arcdps's: without them a log has none of their condition damage.
    #[test]
    fn condition_estimates_are_written_by_default() {
        assert!(WvwRules::default().condi_write);
    }
}
