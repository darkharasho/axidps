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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Logs carry the condition model's estimates for other players by default, as EVTC logs
    /// carry arcdps's: without them a log has none of their condition damage.
    #[test]
    fn condition_estimates_are_written_by_default() {
        assert!(WvwRules::default().condi_write);
    }
}
