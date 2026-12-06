// What the hub's Updates tab says about the launcher's self-update status
// ({current, latest, state, update_now, restart_game}, written by the launcher to
// update-status.json).
function updateText(s) {
  if (!s) return "";
  const v = s.latest;
  switch (s.state) {
    case "up_to_date": return restartGame(s) ? "Restart the game to finish updating" : "Up to date";
    case "available": return `Version ${v} available`;
    case "waiting_for_game": return `Version ${v} is ready: restart the game to install it`;
    case "managed_by_axiom": return `Version ${v} available in AxiOM`;
    case "check_failed": return "Couldn't check for updates";
    case "verify_failed": return "Download failed its check; will retry";
    case "applying": return `Installing ${v}…`;
    default: return "";
  }
}
// Whether AxiDPS is updated but the game still runs the in-game part of an older version (after
// **Update now**): restarting the game finishes the update.
function restartGame(s) {
  return !!s && s.state === "up_to_date" && s.restart_game === true;
}
// Whether Software Update's card shows a version on its way (an arrow) rather than a check.
function updateComing(s) {
  return !!s && (/^(available|waiting_for_game|applying|managed_by_axiom)$/.test(s.state) || restartGame(s));
}
// Whether Software Update offers **Update now**: a version waits for the game to close, and the
// launcher says it can install it with the game running (its in-game part matches the one loaded).
function canUpdateNow(s) {
  return !!s && s.state === "waiting_for_game" && s.update_now === true;
}
// The note under Software Update's version: what Update now does, when it's offered.
const UPDATE_NOW_NOTE = "Update now installs it while you play. The fight in progress is cut in two, " +
  "and the overlay is gone for a few seconds. The in-game part updates the next time you start the game.";
// The question before Update now installs.
const UPDATE_NOW_ASK = "Install the update now? The fight in progress is cut in two and the overlay " +
  "disappears for a few seconds while AxiDPS restarts. The in-game part updates the next time you start the game.";
// The note when automatic updates are on and Update now isn't offered.
const UPDATE_LATER_NOTE = "New versions install when you close the game.";
// The note while the game still runs the older in-game part.
const RESTART_GAME_NOTE = "AxiDPS is updated. Its in-game part updates the next time you start the game.";
// Software Update's note under the version, or "" for none.
function updateNote(s, auto) {
  if (canUpdateNow(s)) return UPDATE_NOW_NOTE;
  if (restartGame(s)) return RESTART_GAME_NOTE;
  return auto ? UPDATE_LATER_NOTE : "";
}
if (typeof module !== "undefined" && module.exports) {
  module.exports = { updateText, restartGame, updateComing, canUpdateNow, updateNote, UPDATE_NOW_ASK, UPDATE_NOW_NOTE,
    UPDATE_LATER_NOTE, RESTART_GAME_NOTE };
}
