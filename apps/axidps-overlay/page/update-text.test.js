const test = require("node:test");
const assert = require("node:assert");
const { updateText, restartGame, updateComing, canUpdateNow, updateNote, UPDATE_NOW_ASK, UPDATE_NOW_NOTE, UPDATE_LATER_NOTE,
  RESTART_GAME_NOTE } = require("./update-text.js");

const cases = [
  [{ state: "up_to_date", latest: null }, "Up to date"],
  [{ state: "available", latest: "0.2.1" }, "Version 0.2.1 available"],
  [{ state: "up_to_date", latest: null, restart_game: true }, "Restart the game to finish updating"],
  [{ state: "waiting_for_game", latest: "0.2.1" }, "Version 0.2.1 is ready: restart the game to install it"],
  [{ state: "waiting_for_game", latest: "0.2.1", update_now: true }, "Version 0.2.1 is ready: restart the game to install it"],
  // A newer version waiting says so, even while the game runs an older in-game part.
  [{ state: "waiting_for_game", latest: "0.2.2", restart_game: true }, "Version 0.2.2 is ready: restart the game to install it"],
  [{ state: "managed_by_axiom", latest: "0.2.1" }, "Version 0.2.1 available in AxiOM"],
  [{ state: "check_failed", latest: null }, "Couldn't check for updates"],
  [{ state: "verify_failed", latest: "0.2.1" }, "Download failed its check; will retry"],
  [{ state: "applying", latest: "0.2.1" }, "Installing 0.2.1…"],
  [null, ""],
  [{ state: "bogus" }, ""],
];
for (const [s, want] of cases) {
  test(`updateText ${JSON.stringify(s)}`, () => assert.strictEqual(updateText(s), want));
}

test("Update now is offered only while waiting for the game, when the launcher says it can", () => {
  assert.strictEqual(canUpdateNow({ state: "waiting_for_game", latest: "0.2.1", update_now: true }), true);
  // An older launcher's status has no update_now; a mismatched release says false.
  assert.strictEqual(canUpdateNow({ state: "waiting_for_game", latest: "0.2.1" }), false);
  assert.strictEqual(canUpdateNow({ state: "waiting_for_game", latest: "0.2.1", update_now: false }), false);
  assert.strictEqual(canUpdateNow({ state: "waiting_for_game", latest: "0.2.1", update_now: "true" }), false);
  for (const state of ["up_to_date", "available", "applying", "managed_by_axiom", "check_failed", "verify_failed"]) {
    assert.strictEqual(canUpdateNow({ state, latest: "0.2.1", update_now: true }), false, state);
  }
  assert.strictEqual(canUpdateNow(null), false);
  assert.strictEqual(canUpdateNow(undefined), false);
});

test("the note under the version says what Update now does, or when updates install", () => {
  const now = { state: "waiting_for_game", latest: "0.2.1", update_now: true };
  const later = { state: "waiting_for_game", latest: "0.2.1", update_now: false };
  assert.strictEqual(updateNote(now, true), UPDATE_NOW_NOTE);
  assert.strictEqual(updateNote(later, true), UPDATE_LATER_NOTE);
  assert.strictEqual(updateNote(null, true), UPDATE_LATER_NOTE);
  assert.strictEqual(updateNote(later, false), "");
  assert.strictEqual(updateNote(null, false), "");
  // The warning names what the player loses: the fight, the overlay for a moment, and when the
  // in-game part follows.
  for (const t of [UPDATE_NOW_NOTE, UPDATE_NOW_ASK]) {
    assert.match(t, /fight in progress is cut in two/);
    assert.match(t, /few seconds/);
    assert.match(t, /next time you start the game/);
  }
  // The hub shows a leading question as the sheet's title.
  assert.match(UPDATE_NOW_ASK, /^[^?]+\?\s+\S/);
});

test("after Update now, the card says the game needs a restart until it has one", () => {
  const after = { state: "up_to_date", latest: null, restart_game: true };
  assert.strictEqual(restartGame(after), true);
  assert.strictEqual(updateComing(after), true);
  assert.strictEqual(updateNote(after, true), RESTART_GAME_NOTE);
  assert.strictEqual(updateNote(after, false), RESTART_GAME_NOTE);
  // An older launcher's status has no restart_game.
  assert.strictEqual(restartGame({ state: "up_to_date", latest: null }), false);
  assert.strictEqual(updateComing({ state: "up_to_date", latest: null }), false);
  assert.strictEqual(restartGame({ state: "up_to_date", restart_game: "true" }), false);
  assert.strictEqual(restartGame(null), false);
  for (const state of ["available", "waiting_for_game", "applying", "managed_by_axiom"]) {
    assert.strictEqual(updateComing({ state, latest: "0.2.1" }), true, state);
  }
  assert.strictEqual(updateComing(null), false);
});
