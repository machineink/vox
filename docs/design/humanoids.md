# Humanoids: one rig, many bodies, all the races

Status: all 41 characters are on the rig. The dwarf is a trial and cannot be chosen yet; the other races are not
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
`data/body_fit.json` lists the same characters with the cut of clothes that fits each (`standard`, `wide` or
`peanut`), and that is what the game reads: a character in it is humanoid (`crates/vox-world/src/agents.rs`). A new body
such as the dwarf's adds a cut. Humanoid means upright, with two arms and two legs. Blue is one. The animals keep their
rigs: `quad`, `biped`, `flier`.

## One set of moves, every body

A move says where hands and feet are on Blue. The solver (`tools/assets/humanoid/body.py`) finds the same place
on another body: a hand on the face lands on that face, and a sole on the floor is flat on it. The builder can then
write a set of clips per body type. Today there is one, for the standard proportions all 41 have; its 179 socials are
3.3 MB.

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

| Body | About | Races |
| --- | --- | --- |
| standard | 1.65 m | human, barbarian, half-elf, vampire, werewolf, demon, satyr, lizardfolk, birdfolk, gargoyle, mutant; and the animals we have |
| slim (new) | 1.7 m | elf, high elf, grey elf, dark elf, sea elf |
| stout (trial) | 1.3 m | dwarf, hill dwarf, deep dwarf, crystal dwarf, half-dwarf |
| small (new) | 1.0 m | halfling, gnome, deep gnome, goblin, kobold, half-kobold, leprechaun, brownie |
| tiny (new) | 0.6 m, hovering | pixie, sprite, faerie |
| big (new) | 2.1 m | orc, half-orc, hobgoblin, gnoll, ogre, half-ogre, troll, half-troll, minotaur |
| giant (new) | 2.4 m to play, larger to meet | giant, fire, frost, cloud and storm giant, titan |
| bony (new) | 1.65 m | skeleton and other undead, to meet |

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
at face height, and 2.4 m. Those you meet have their real size.

## Known limits

- **Feet slide when walking, as they do today.** The game walks at 4.5 m/s; the clip's feet cover about 1.6 m/s.
  Short legs make it plainer. Fixing it means quicker, longer steps or a slower walk, and that is a choice about
  how the game feels.
- A beard hides the chest, so what is worn there will not show on a dwarf.
- The dwarf has six clips of his own. He needs the 65 shared ones fitted to his body.
- Brows, mouths and eyes are the flat ones every character shares.

## Order

1. Done: the solver, the mark, protocol 23, and the 41 characters moved over.
2. The stout set: the dwarf, playable and met, with clothes cut to fit.
3. Then a body at a time: slim, big, small, bony for the Crypt, tiny, giant.
4. Centaur, dragon and insect folk.

The look stays as it is: plain 5 cm blocks. A finer, bump-mapped look was tried on Blue and the dwarf on 2026-12-31 and
the owner chose to keep the old one for now. It is on the branch `fine-models`.

## Try it

    python3 tools/assets/build_humanoid.py --sheet out.png
    vox-client --model models/variants/humanoid_dwarf.glb
