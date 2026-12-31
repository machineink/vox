# Humanoids: one rig, many bodies, all the races

Status: the trial is built (Blue and a dwarf) and is not in the shipped game. The owner asked on 2026-12-31
for wrists, ankles and the rest, for a mark that says who is humanoid, and for all the races of SMAUG and other
MUDs, to play and to meet.

![Today's Blue, Blue on the new rig and a dwarf, doing the same moves](img/humanoid-trial.png)

## The rig

Fifteen joints; today's has ten. New ones are in bold.

    Hips > Chest* > Head
           Chest* > UpperArm > LowerArm > Hand*      (each side)
    Hips > UpperLeg > LowerLeg > Foot*               (each side)        * new: chest, hands, feet

- **No fingers.** Hands are small blocks. They change shape instead: palm, point, thumb, and later fist and grip.
- **Places to hold and wear things** have the same names on everyone: `Hold_L`, `Hold_R`, `Back`, `Hip_L`,
  `Hip_R`. A held thing points out along the hand's +Z.
- `Tail`, wings and horns are extra parts, not other rigs.

## Marked, not guessed

Each model says what it is, in its file: `"rig": "humanoid", "body": "stout"`. `rig` says which clips fit;
`body` says which proportions, and so which cut of clothes. The game now guesses from a joint named `Hips`
(`crates/vox-world/src/agents.rs`), which goes away. Humanoid means upright, with two arms and two legs. Blue is
one. The animals keep their rigs: `quad`, `biped`, `flier`.

## One set of moves, every body

A move says where hands and feet are on Blue. The solver (`tools/assets/humanoid/body.py`) finds the same place
on another body: a hand on the face lands on that face, and a sole on the floor is flat on it. The builder then
writes a set of clips per body type, about 1.5 MB for the 179 socials. A client loads only the sets it can see.

The trial's builder measures this from the finished files. Over six clips on both bodies, no foot goes more than
1 cm into the floor and one is always down; in the facepalm the hand touches the face.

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

These come from one owner's books, games or films, so they get our own name and look, or are left out:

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

A look first: no strengths or weaknesses, so nobody has to pick a race to win.

**Size.** Everyone who plays keeps one body for walking and being hit, 1.8 m tall, whatever they look like.
Otherwise a pixie is hard to hit and a giant cannot use a door. Played looks stay between the pixie, who hovers
at face height, and 2.4 m. Those you meet have their real size.

## Known limits

- **Feet slide when walking, as they do today.** The game walks at 4.5 m/s; the clip's feet cover about 1.6 m/s.
  Short legs make it plainer. Fixing it means quicker, longer steps or a slower walk, and that is a choice about
  how the game feels.
- A beard hides the chest, so what is worn there will not show on a dwarf.
- The trial has six clips. Today's 65 shared body clips and each character's own have to be carried over; new
  joints can rest at first.

## Order

1. The solver, the mark and the builder for real; raise the protocol, since poses name joints by number.
2. Move the 41 characters over. Nothing should look worse; a picture of each, before and after.
3. The stout set: the dwarf, playable and met, with clothes cut to fit.
4. Then a body at a time: slim, big, small, bony for the Crypt, tiny, giant.
5. Centaur, dragon and insect folk.

## Try it

    python3 tools/assets/build_humanoid.py --sheet out.png
    vox-client --model models/variants/humanoid_dwarf.glb
