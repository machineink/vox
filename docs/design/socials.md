# Social emotes

179 emotes every character can do: bow, hug, facepalm, roll about laughing, tango, sit. They are named
after the socials of the SMAUG MUD family, the one-word actions (`bow`, `rofl`, `hug`) its players typed.

## Where they come from, and what we took

The lists read were `socials.dat` from SMAUG 1.4a (384 socials) and SmaugFUSS (501), 517 different names
together. SMAUG, and the Merc and Diku code it grew from, may not be used for profit, and asks for credit
at login. So Vox takes **the names only**, which are ordinary words. Every animation is our own, and none of
the lists' text (`You bow deeply.`) is in the repository. Do not add it.

`tools/assets/socials/words.py` accounts for all 517 names:

- 426 ask for an emote. Several words share one where the act is the same (`kiss`, `smooch`), and nine ask for
  a clip the characters already had (`punch` is `Jab`).
- 91 are left out, each with its reason in `LEFT_OUT`: sexual or unwanted touching, cruelty, real people,
  franchises and slurs, things that are only said, and acts that need a prop we do not have.

## How they work

- `assets/emotes/socials.glb` is one file of clips on the shared rig, with no meshes. Bodies of other proportions have
  their own, `socials_<body>.glb` ([humanoids.md](humanoids.md)). The client adds it to a
  character's animation graph beside the model's own clips (`crates/vox-world/src/socials.rs`), as it does a
  pack's emotes. A new emote changes no model, and the 41 models do not each carry a copy.
- `assets/emotes/socials.json`, built into the program, gives each emote's name, its group, whether it goes on
  until you move, and its words.
- A model's own clip wins over a social emote of the same name, and so does an installed pack's.
- Nothing new goes over the wire. Others see an emote because your pose is streamed, so older clients see
  them too.
- An agent on the shared rig can do them: a brain's or a dialogue's `emote` takes a name or a word (`bow`).
  Fauna (chickens, cows) have other rigs and cannot.
- `world:emote:rofl` does one from the control page or a script.

An emote aimed at someone (hug, high five) turns you to whoever is locked on, but touches nobody: the other
player does not move, and the hands stop where a character of the same size would be.

## Changing them

The moves are in `tools/assets/socials/` (`talk.py`, `feelings.py`, `body.py`, `play.py`, `others.py`),
written as where the hands and feet are (`tools/assets/humanoid/body.py` finds the joints). The builder keeps bodies on the floor and refuses a
move with a bad name, time or word.

```
python3 tools/assets/build_socials.py                                  # writes both files
python3 tools/assets/build_socials.py --check                          # are they up to date?
python3 tools/assets/build_socials.py --sheet out.png Bow Wave --model cat   # a picture to look at
```

The moves are written for the humanoid rig's solver ([humanoids.md](humanoids.md)), which keeps feet flat and bends the
back. The rig has no fingers, so they are read from the head, arms and face. The rules on
what characters may be shown doing (`AGENTS.md`, hard constraints) hold here too.
