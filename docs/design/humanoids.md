# Humanoids: one rig, many bodies, all the races

Status: built. The first 41 characters and 30 of the MUDs' folk are on the rig. Centaurs, dragons and insect folk are not
begun. The owner asked on 2026-12-31 for wrists, ankles and the rest, for a mark that says who is humanoid, and for
all the races of SMAUG and other MUDs, to play and to meet.

![The first Blue, Blue on the new rig and a dwarf, doing the same moves; the last row is an old and a new attack](img/humanoid-trial.png)

## The rig

Fifteen joints; the first rig had ten. New ones have a star.

    Hips > Chest* > Head
           Chest* > UpperArm > LowerArm > Hand*      (each side)
    Hips > UpperLeg > LowerLeg > Foot*               (each side)        * new: chest, hands, feet

- **No fingers.** Hands are small blocks. They change shape instead: palm, point and thumb, and later fist and grip.
- **Places to hold and wear things** have the same names on everyone: `Hold_L`, `Hold_R`, `Back`, `Hip_L`,
  `Hip_R`. A held thing points out along the hand's +Z.
- `Tail`, wings and horns are extra parts, not other rigs.

## Marked, not guessed

Each model says what it is, in the `extras` of its `Character` node: `"rig": "humanoid", "body": "standard"`.
`data/body_fit.json` lists the same characters with their bodies, and that is what the game reads: a character in it is
humanoid (`crates/vox-world/src/agents.rs`). On the standard bones it says which cut of clothes fits (`standard`, `wide` or
`peanut`); for the rest it names the body (`stout`, `slim`, `small`, `tiny`, `big`, `giant`). Humanoid means upright, with two arms and two legs. Blue is one. The animals keep their
rigs: `quad`, `biped`, `flier`.

## One set of moves, every body

A move says where hands and feet are on Blue. The solver (`tools/assets/humanoid/body.py`) finds the same place
on another body: a hand on the face lands on that face, and a sole on the floor is flat on it.

- **The social emotes** are solved for each body: `assets/emotes/socials_<body>.glb`, about 3 MB each. A client loads the
  file of its own character's body, and of the bodies of those it meets who are run by the server. Other players need
  none: their poses are sent.
- **The 89 shared clips** were made for Blue. `tools/assets/humanoid/fit.py` works out where his hands and feet are and puts
  them in the same place on the body. `python3 -m humanoid.check_races` (from `tools/assets`) measures it: nobody sinks more
  than 5 cm lower than he does (the pixie, in the air, is not held to that), and hands at his face are within 10 cm of theirs.
- **Clothes** are the standard cut, stretched. A model with another body has a `Fit_<joint>` node on each
  joint, and on the head if that is another size, shaped to turn what fits the standard body into what fits this one, and clothes, hats and held things hang on it. The game, the launcher and
  the site look for that node first. Armour or horns that are part of a race can poke through what it wears.

`python3 tools/assets/build_humanoid.py` builds the trial and fails if, over six clips on both bodies, a foot misses its
place by 1 cm, goes 1 cm into the floor or floats 1 cm when it should be down, a kneeling knee is off the floor, or the
middle of the hand is not over the face in the facepalm.

## The 41 characters

Their bodies are still written as ten parts and their older clips as ten joints. `tools/assets/humanoid/carry.py` cuts the
parts at the new joints and carries the clips over as each file is written:

- Legs and feet stay where they were, and hands where they were against the face. A bow is shared between the hips and
  the chest, so the head moves by up to 8 cm. `python3 -m humanoid.compare <old models>` (from `tools/assets`) measures it.
- Walk and Run keep their stride, with feet that roll at the ankle and no longer sink. Idle is new.
- Every clip is smoothed to 120 poses a second (`curves.py`), keeping only the keys a straight line would miss.
- Clothes are cut at the same joints. Things held hang on the hand.

The protocol went to 23 with this, because a pose names a character's parts by number.

A pack's character or emote made for the first rig is refused with a reason (`vox-dist` checks where each joint hangs):
it would load and then hardly move. A worn item still loads. One on `LowerArm_R` does not follow the wrist, and one on
`Hips` does not bend with the chest. Items may also hang on `Hold_L`, `Hold_R`, `Hip_L`, `Hip_R` and `Back`.

## The races

From the race tables of SMAUG 1.4a, SmaugFUSS, ROM, Anatolia, Moosehead, Envy, Greed, Lowlands, Magma,
Luminari, DikuMUD III and others. As with the socials, only names are used, with no text, numbers or code.

| Body | Height | Races |
| --- | --- | --- |
| standard | 1.65 m | human, half-elf, vampire, satyr, lizardfolk, birdfolk, demon, skeleton, skeleton archer, Crypt Lord |
| slim | 1.7 m | elf, high elf, dark elf, sea elf |
| stout | 1.3 m | dwarf, hill dwarf, deep dwarf |
| small | 1.15 m | halfling, gnome, goblin, kobold |
| tiny | 0.55 m, hovering | pixie, sprite |
| big | 2.0 m | orc, ogre, troll, minotaur, gnoll |
| giant | 2.3 m | frost giant, fire giant |

From the tables and not made yet: barbarian, werewolf, gargoyle, mutant, half-orc, half-ogre, half-troll, half-dwarf,
half-kobold, crystal dwarf, grey elf, hobgoblin, leprechaun, brownie, faerie, cloud and storm giant, titan.

Three need a rig of their own, and come last: **centaur** (four legs under a chest and arms), **dragon**, and an
**insect folk** with four arms. The rest of the tables are beasts (bear, wolf, bat, spider), for the animal rigs.

### Names we should not use

Most of these belong to one owner's books, games or films. The rest are old words that one game is now known for. They
get our own name and look, or are left out:

| In the tables | Instead |
| --- | --- |
| hobbit, kender | halfling |
| gith, githyanki, githzerai | left out, or a people of our own |
| illithid, mind flayer, beholder, modron, neogi, thri-kreen, ixitxachitl, trelux | left out; insect folk covers thri-kreen and trelux |
| drow, svirfneblin, duergar | dark elf, deep gnome, deep dwarf |
| silvanesti, qualinesti, kagonesti | high elf, grey elf |
| mrrshan, felar | the cats |
| slith | lizardfolk |
| smurf, rockbiter | left out |

This is caution, not legal advice. A few names nobody could place (yinn, volare, lasher, rockseer) are left out too.
Humans and the rest are invented people: the rule against real likenesses stands.

## What a race is, in the game

The owner settled both of these on 2026-12-31.

**A look.** No strengths or weaknesses, so nobody has to pick a race to win.

**Size.** Everyone who plays keeps one body for walking and being hit, 1.8 m tall, whatever they look like.
Otherwise a pixie is hard to hit and a giant cannot use a door. Played looks stay between the pixie, who hovers
at face height, and 2.3 m. The Crypt's skeletons, archers and lord are the first of them to meet.

## Known limits

- **Feet slide when walking, as they do today.** The game walks at 4.5 m/s; the clip's feet cover about 1.6 m/s.
  Short legs make it plainer. Fixing it means quicker, longer steps or a slower walk, and that is a choice about
  how the game feels.
- A beard hides the chest, so what is worn there does not show on a dwarf.
- Brows, mouths and eyes are the flat ones every character shares, so a skeleton has a lip-red mouth.

## Order

1. Done: the solver, the mark, protocol 23, the 41 characters, seven bodies and 30 of their folk.
2. The rest of the tables, on the bodies there are.
3. Centaur, dragon and insect folk, which need rigs of their own.

The look stays as it is: plain 5 cm blocks. A finer, bump-mapped look was tried on Blue and the dwarf on 2026-12-31 and
the owner chose to keep the old one for now. It is on the branch `fine-models`.

## Try it

    python3 tools/assets/build_humanoid.py --sheet out.png
    vox-client --model models/variants/humanoid_dwarf.glb
