// What the hub's Updates tab says about the launcher's self-update status
// ({current, latest, state, update_now}, written by the launcher to update-status.json).
function updateText(s) {
  if (!s) return "";
  const v = s.latest;
  switch (s.state) {
    case "up_to_date": return "Up to date";
    case "available": return `Version ${v} available`;
    case "waiting_for_game": return `Version ${v} installs when you close the game`;
    case "managed_by_axiom": return `Version ${v} available in AxiOM`;
    case "check_failed": return "Couldn't check for updates";
    case "verify_failed": return "Download failed its check; will retry";
    case "applying": return `Installing ${v}…`;
    default: return "";
  }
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
// Software Update's note under the version, or "" for none.
function updateNote(s, auto) {
  if (canUpdateNow(s)) return UPDATE_NOW_NOTE;
  return auto ? UPDATE_LATER_NOTE : "";
}
if (typeof module !== "undefined" && module.exports) {
  module.exports = { updateText, canUpdateNow, updateNote, UPDATE_NOW_ASK, UPDATE_NOW_NOTE, UPDATE_LATER_NOTE };
}
