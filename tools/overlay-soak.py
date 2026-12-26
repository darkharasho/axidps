#!/usr/bin/env python3
"""Memory soak for the overlay host, without the game: run the real host headless (cage, software
rendering) on private files, play fights through the live and combat feeds, and record its memory
over time, with Servo's own memory report beside it.

    python3 tools/overlay-soak.py --minutes 30 --out /tmp/soak-mine --setup mine
    python3 tools/overlay-soak.py --minutes 30 --out /tmp/soak-bare --setup bare

--setup mine copies ~/.config/axidps/ui.json and ~/.config/axidps/plugins into the run folder (the
saved layout, theme and plugins as they are; developer tools off). --setup bare starts from no
ui.json and no player plugins. Nothing in ~/.config/axidps is written.

Fights: --fight seconds of fight (live feed every second, combat feed twice a second at --eps events
a second), then --rest seconds out of combat, over and over.

Writes samples.csv (time, phase, RSS, PSS, anon, swap of the host) and the host's mem-<n>.json
Servo reports (AXIDPS_MEM_REPORT) to --out; `--summary DIR` prints the growth table of a finished run.
"""
import argparse, glob, importlib.util, json, os, random, shutil, subprocess, sys, time

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
spec = importlib.util.spec_from_file_location("fakedll", os.path.join(ROOT, "tools/overlay-fake-dll.py"))
fd = importlib.util.module_from_spec(spec)
spec.loader.exec_module(fd)

CONFIG = os.path.expanduser("~/.config/axidps")


def host_pid(proc):
    """The axidps-overlay process: the child of cage (or the process itself)."""
    for _ in range(100):
        try:
            kids = open(f"/proc/{proc.pid}/task/{proc.pid}/children").read().split()
        except OSError:
            kids = []
        for k in kids:
            try:
                if "axidps-overlay" in open(f"/proc/{k}/comm").read():
                    return int(k)
            except OSError:
                pass
        if "axidps-overlay" in open(f"/proc/{proc.pid}/comm").read():
            return proc.pid
        time.sleep(0.1)
    raise SystemExit("no axidps-overlay process under the host")


def mem_kb(pid):
    out = {}
    for line in open(f"/proc/{pid}/smaps_rollup"):
        parts = line.split()
        if len(parts) >= 3 and parts[2] == "kB":
            out[parts[0].rstrip(":")] = int(parts[1])
    return out


def live(path, t, fighting, n=50):
    """A squad of `n` with the demo feed's shape; numbers grow while fighting."""
    names = [f"Player {i}" for i in range(n)]
    ps = [dict(name=nm, account=f"Acct{i}.{1000 + i}", prof=1 + i % 9, elite=0, group=1 + i // 5,
               me=i == 3, damage=(900000 - i * 9000) * t // 60, power=0, condi=0,
               dps=(900000 - i * 9000) / 60.0, downs=i % 3, kills=i % 2, deaths=0, downed=i % 2,
               taken=300000 - i * 1000, strips=10 - i % 10, cleanses=3 + i % 7,
               boons=fd.demo_boons(i, t * 1000)) for i, nm in enumerate(names)]
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        json.dump(dict(v=1, t=int(time.time() * 1000), state="fight" if fighting else "idle",
                       fight=dict(duration_ms=t * 1000, map=38), players=ps), f)
    os.replace(tmp, path)


class Combat:
    """The combat feed as core writes it: the last 1.5 s of events, numbered, twice a second."""

    SKILLS = {5491: "Fireball", 5548: "Lava Font", 10273: "Well of Corruption", 9093: "Bane Signet",
              29519: "Mantra of Solace", 737: "Burning", 736: "Bleeding", 740: "Might", 1122: "Stability"}

    def __init__(self, path, eps):
        self.path, self.eps, self.seq, self.win = path, eps, 0, []
        self.run = random.randrange(1, 2**31)

    def agents(self):
        a = {str(100 + i): dict(kind="squad", name=f"Player {i}", account=f"Acct{i}.{1000 + i}",
                                prof=1 + i % 9, elite=0, spec="", group=1 + i // 5, me=i == 3)
             for i in range(50)}
        a.update({str(500 + i): dict(kind="player", team=705, prof=1 + i % 9, elite=0, spec="")
                  for i in range(60)})
        return a

    def tick(self, fighting, dt=0.5):
        now = int(time.time() * 1000)
        if fighting:
            for _ in range(int(self.eps * dt)):
                self.seq += 1
                src, dst = (100 + random.randrange(50), 500 + random.randrange(60))
                if random.random() < 0.4:
                    src, dst = dst, src
                kind = random.choice(["strike", "strike", "strike", "condi", "heal", "buff", "cast"])
                skill = random.choice(list(self.SKILLS))
                e = dict(type=kind, src=src, dst=dst, skill=skill, seq=self.seq, t=now)
                if kind in ("strike", "condi", "heal"):
                    e["value"] = random.randrange(100, 8000)
                if kind == "strike":
                    e["result"] = random.choice(["normal", "crit", "crit", "glance"])
                if kind in ("condi", "heal"):
                    e["barrier"] = 0
                self.win.append(e)
        self.win = [e for e in self.win if e["t"] > now - 1500][-4000:]
        if not self.win:
            return
        v = dict(v=1, run=self.run, t=now, first=self.win[0]["seq"], last=self.win[-1]["seq"], dropped=0,
                 events=self.win, agents=self.agents(), skills={str(k): n for k, n in self.SKILLS.items()})
        tmp = self.path + ".tmp"
        with open(tmp, "w") as f:
            json.dump(v, f)
        os.replace(tmp, self.path)


def summary(d):
    rows = [l.strip().split(",") for l in open(os.path.join(d, "samples.csv"))][1:]
    if not rows:
        return
    first, last = rows[0], rows[-1]
    mins = (float(last[0]) - float(first[0])) / 60
    print(f"{d}: {mins:.1f} min, RSS {int(first[2]) // 1024} → {int(last[2]) // 1024} MB "
          f"(peak {max(int(r[2]) for r in rows) // 1024} MB), PSS {int(first[3]) // 1024} → {int(last[3]) // 1024} MB")
    reps = sorted(glob.glob(os.path.join(d, "mem-*.json")), key=lambda p: int(p.rsplit("-", 1)[1].split(".")[0]))
    if len(reps) < 2:
        return

    def flat(p):
        out = {}
        for proc in json.load(open(p))["results"]:
            for r in proc["reports"]:
                key = "/".join(r["path"][:4])
                out[key] = out.get(key, 0) + r["size"]
        return out
    a, b = flat(reps[0]), flat(reps[-1])
    keys = sorted(set(a) | set(b), key=lambda k: -(b.get(k, 0)))
    print(f"  Servo report {os.path.basename(reps[0])} → {os.path.basename(reps[-1])} (MB, top 40 by size):")
    for k in keys[:40]:
        print(f"  {a.get(k, 0) / 2**20:9.1f} → {b.get(k, 0) / 2**20:9.1f}  ({(b.get(k, 0) - a.get(k, 0)) / 2**20:+8.1f})  {k}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default=os.path.join(ROOT, "apps/axidps-overlay/target/release/axidps-overlay"))
    ap.add_argument("--out", required=False)
    ap.add_argument("--setup", choices=["mine", "bare"], default="mine")
    ap.add_argument("--minutes", type=float, default=30)
    ap.add_argument("--fight", type=int, default=180)
    ap.add_argument("--rest", type=int, default=60)
    ap.add_argument("--eps", type=int, default=400, help="combat events a second in a fight")
    ap.add_argument("--screen", default="2560x1440")
    ap.add_argument("--env", action="append", default=[], metavar="K=V", help="extra environment for the host")
    ap.add_argument("--summary", metavar="DIR")
    a = ap.parse_args()
    if a.summary:
        summary(a.summary)
        return
    if not a.out:
        raise SystemExit("--out is required")
    w, h = a.screen.split("x")
    fd.SCREEN_W, fd.SCREEN_H = int(w), int(h)
    d = os.path.abspath(a.out)
    if os.path.exists(d):
        shutil.rmtree(d)
    os.makedirs(d)
    ui, livep = os.path.join(d, "ui.json"), os.path.join(d, "live.json")
    user_plugins = os.path.join(d, "user-plugins")
    if a.setup == "mine":
        saved = json.load(open(os.path.join(CONFIG, "ui.json")))
        saved["dev"] = False
        saved["devtools"] = False
        json.dump(saved, open(ui, "w"))
        shutil.copytree(os.path.join(CONFIG, "plugins"), user_plugins, symlinks=True)
    else:
        os.makedirs(user_plugins)
    live(livep, 0, False)
    combat = Combat(os.path.join(d, "axidps-combat.json"), a.eps)
    shm_path = f"/dev/shm/axidps-overlay-soak-{os.getpid()}"

    class A:  # what start_host reads
        host, page, headless = a.host, os.path.join(ROOT, "apps/axidps-overlay/page/index.html"), True
    env = dict(AXIDPS_MEM_REPORT=d, **dict(kv.split("=", 1) for kv in a.env))
    proc = fd.start_host(A, d, shm_path, ui, livep, user_plugins, env_extra=env)
    try:
        shm = fd.wait_shm(shm_path, 60)
        dll = fd.Dll(shm)
        shm.put("<I", fd.GAME_STATE, (1 << 31) | (1 << 30) | 5)  # in the world, WvW
        pid = host_pid(proc)
        csv = open(os.path.join(d, "samples.csv"), "w")
        csv.write("t,phase,rss_kb,pss_kb,anon_kb,swap_kb\n")
        start = time.time()
        end = start + a.minutes * 60
        next_sample = start
        fight_t = 0
        while time.time() < end:
            if proc.poll() is not None:
                raise SystemExit(f"host exited ({proc.returncode}); see {d}/host.log")
            el = time.time() - start
            cyc = el % (a.fight + a.rest)
            fighting = cyc < a.fight
            fight_t = int(cyc) if fighting else fight_t
            combat.tick(fighting)
            if int(el * 2) % 2 == 0:
                live(livep, fight_t, fighting)
            if time.time() >= next_sample:
                m = mem_kb(pid)
                csv.write(f"{el:.0f},{'fight' if fighting else 'rest'},{m.get('Rss', 0)},{m.get('Pss', 0)},"
                          f"{m.get('Anonymous', 0)},{m.get('Swap', 0)}\n")
                csv.flush()
                print(f"{el / 60:5.1f} min  {'fight' if fighting else 'rest '}  RSS {m.get('Rss', 0) // 1024} MB"
                      f"  (heartbeat gap {dll.longest:.2f} s{'' if dll.thread.is_alive() else ', heartbeat thread DEAD'})", flush=True)
                next_sample += 30
            dll.run(0.5)
        print("done")
    finally:
        fd.stop_host(proc, shm_path)
    summary(d)


if __name__ == "__main__":
    main()
