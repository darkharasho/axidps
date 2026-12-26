# Healing and sharing

axidps counts healing and barrier itself; you don't need a separate healing addon. Squadmates
who run axidps can also share theirs with you over the **relay**, so everyone sees the whole
group's healing. Squadmates who share through the **arcdps healing stats** addon count too, and
see yours: see [arcdps healing stats users](#arcdps-healing-stats-users).

## What the game tells you

The game reports a heal only when it involves you: heals and barrier you (or your pets and
minions) give, and those you receive. So without sharing:

- **Your own** healing and barrier are complete.
- **Anyone else's** numbers are only what passed between you: what they gave you, or what you
  gave them. These numbers are shown dimmed.

A squadmate who shares over the relay, or with the arcdps healing stats addon, sends you
everything the game reports to them, so their numbers are complete too.

## Where healing shows

- **The Healing window** lists the whole squad, zeros included, like the meter. Its columns
  are **Heal** (healing given), **Barr** (barrier given) and **HPS** (healing and barrier given
  per second). The footer has the squad's totals and the [sharing mark](#the-sharing-mark).
- **The Fight window** shows **Your healing**: your healing plus barrier.
- **Details:** click a player in the Healing window for their Healing or Heal in view, by skill
  or by player. For someone who isn't sharing, its footer says "only what passed between you".
- **Your own windows** can show Healing, Barrier, Healing per second, Healing received and
  Barrier received (see [Custom window stats](../custom-windows-stats.md)).
- **Logs** carry healing rows in the format the arcdps healing stats addon writes, including
  the heals squadmates shared. See [Logs](logs.md).

## Sharing over the relay

Sharing is on by default. The setting is **Share healing and condi damage**
on the hub's **Combat & logs** page. It sends your heals and your exact condition
damage to squad and party members running axidps, and shows theirs.

### When it connects

axidps connects to the relay while you are **in a squad or party** and **your account name is
known**, in a fight or not. It stays connected between fights, so the Healing window can show
who runs axidps. Solo, it doesn't connect.

If the connection drops, it tries again after 1 s, then waits twice as long each time, up to
30 s.

### What is sent

When it connects, your client says who it is: your **account name** and its axidps version.

While connected, it sends batches (at most four a second) of:

- **Heals and barrier the game reports to you**: when, from whom and to whom, the skill, the
  amounts, whether it was a heal over time, and whether the target was downed. Players are named
  by account name; pets and minions by their owner's account and their kind; anything else by
  its kind only.
- **Your own condition damage ticks** (yours and your minions'): when, the target, the
  condition, and the game's exact amounts. An enemy player has no name, so they are described by
  profession, elite specialization, team and where they stood when the tick landed.
- **When you enter and leave combat**. Like the healing addon, peers count the heals you send
  only while you are in combat.
- The game's instance ids of both ends of each heal or tick, so peers on the same map can tell
  apart, say, two minions of one kind.

Nothing is sent while sharing is off. Heals that can't be sent within 5 s are dropped.

### Rooms and privacy

Everyone in your squad or party joins the same **room** on the relay. axidps reads a 16-byte
key for your squad or party, the same for every member. It names the room by a SHA-256 hash of
that key, so the relay gets the room's hash, never the key. A new squad or party is a new room.

The relay passes each batch to the others in the room, marked with the sender's account name.
The first time an account joins a room, the relay binds the name to that connection and hands
back a token; your client keeps it in memory only and must show it to join that room under that
name again. Another client can't take your name in a room you're bound to. The relay also tells
your client which other accounts are connected in the room.

The relay server's code isn't in this repository. What it receives is what is listed above:
your account name, the room hash, and the batches.

The relay counts how many different players use it each day and each month. For that it keeps
a keyed hash of your account name, one for the day and one for the month, never the name itself.
The hashes can't be turned back into names, and a new day or month gives new ones, so the count
can't follow anyone over time.

### arcdps healing stats users

Squadmates who run arcdps with the healing stats addon, with its sharing turned on, send their
heals to that addon's server. With **Share healing and condi damage** on, axidps connects there
too. Their healing and barrier show in the Healing window, Details and logs like a relay
squadmate's, and yours show in their addon like another addon user's.

- **When:** like the relay, while you are in a squad or party and your account name is known.
  If the connection drops it tries again after 1 s, doubling up to 30 s.
- **What is sent:** your account name and your character's id on the current map (the game's
  instance id); the account names and ids of squadmates who aren't on the relay, so the server
  knows who to pass your heals to; and, in the addon's own format, the healing and barrier you
  (or your minions) give, when you enter and leave combat, and the time of your latest damage
  (at most once a second), which the addon uses to time the fight. Damage amounts, buffs and
  anything else aren't sent.
- **What you get:** heals and barrier the addon reports that its user (or their minions) gave
  or received, and when they enter and leave combat. As with the relay, their heals count only
  while they are in combat.
- **Same map only.** The addon names players by their id on the map, so heals arrive only from
  squadmates on your map instance.
- **One copy.** A squadmate who shares both ways counts once: the relay's copy is used. Two
  axidps users don't send each other anything through the addon's server.
- **One connection per account.** If you also run the addon on the same account, the server
  keeps one of the two connections; axidps then stays off that server for 30 minutes so they
  don't keep replacing each other.

The server is `evtc-rpc.kappa322.com`, run by the addon's author, who agreed to axidps
connecting. Like the relay, it sees what is listed above. axidps uses the addon's current format
until the shared format proposed in
[gw2-squad-share](https://github.com/darkharasho/gw2-squad-share) is agreed.

### The sharing mark

At the right of the Healing window's footer, a light and a word say who in your group runs axidps:

| Mark | Meaning |
| --- | --- |
| Sharing | No other squadmate running axidps is connected. |
| Sharing +*N* | *N* squadmates running axidps are connected. |
| Green light | Connected to the room. |
| Grey light | Sharing is on but you're not in a squad or party (or your account isn't known yet). It connects when you join one. |
| Red light | The connection dropped; it is retrying. |
| Sharing off | The setting is off. |

The mark is part of the footer, so turning a window's footer off (its page in the hub, under Display) hides it too.

Hover the mark for the connection state and the list: each squadmate with their account name, marked **sharing now**
(heard from in the last 5 s) or **online** (connected, nothing heard just now). Squadmates who
share with the arcdps healing stats addon are listed as **arcdps healing stats**, marked
**sharing now** or **shared recently** (heard from in the last 10 minutes). With nobody else it
says "No squadmates running axidps yet".

A squadmate shown as connected counts as complete in the Healing window even before their first
heal arrives.

## Condition damage

The same applies to condition damage: the game tells you exact condition ticks only for your
own. For other players, axidps estimates them, and those numbers are dimmed (Details says
"condition damage estimated"). A squadmate sharing over the relay sends their exact ticks, so
theirs are exact.
