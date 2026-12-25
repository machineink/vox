#!/usr/bin/env python3
"""The character catalogue for the web: who you can be and what you can wear.

Reads the models that have portraits (assets/portraits/<id>.png), their names from
data/cast_manifest.json, and the wardrobe from bins/vox-avatar/src/character/wardrobe.rs, and writes
data/characters.json and data/wardrobe.json, which the directory serves to the character
creator.

    python3 tools/assets/build_catalogue.py
"""
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
cast = {c["id"]: c for c in json.loads((ROOT / "data/cast_manifest.json").read_text())["characters"]}
GROUPS = {"blue": "Main", "cat": "Animals", "dog": "Animals", "donkey": "Animals", "rhino": "Animals", "peanut": "Animals", "capybara": "Cast", "brain": "Cast", "pub": "Cast", "pub_firefighter": "Cast", "pub_xmas_firefighter": "Cast"}
NAMES = {"blue": "Blue", "scene_all": "Lead", "peanut": "Peanut", "roasted_miami": "Miami Travis",
         "roasted_army": "Army peanut", "roasted_cook": "Fry cook peanut", "roasted_garbage": "Garbage collector peanut",
         "roasted_medic": "Medic peanut", "roasted_riot": "Riot peanut", "capybara": "Yuzu", "brain": "The Brain", "pub": "Pub",
         "pub_firefighter": "Pub (firefighter)", "pub_xmas_firefighter": "Pub (Christmas firefighter)"}

# Vox's main character comes first, and is who a new player starts as
MAIN = "blue"
# from each builder's note (build_animals.py, build_roasted.py) and docs/avatar/manual.md
ABOUT = {"scene_all": "The original lead, no longer the main character: red cap, blue overalls over a white undershirt, short brown beard.",
         "cat": "Grey tabby cat: striped back and crown, white chest and socks, pink nose, whiskers, tall tail.",
         "dog": "Golden-furred dog: cream muzzle and paws, floppy brown ears, red bandana with a gold tag.",
         "donkey": "Donkey in a blue blazer over an open-collar white shirt and jeans; tall ears, dark mane, pale muzzle.",
         "rhino": "Rhino in a navy suit, white shirt, red tie and flag pin; big ivory horn, wrinkled grey hide.",
         "peanut": "Original peanut character: two-lobed dimpled shell, stick limbs, cream hands, orange ball cap, sneakers.",
         "roasted_army": "Roasted peanut as an army man: olive helmet with chin strap, webbing, belt pouches, radio pack, rifle slung on the back, combat boots.",
         "roasted_cook": "Roasted peanut as a fry cook: red uniform, white apron with a name tag, paper fold hat, black work shoes.",
         "roasted_garbage": "Roasted peanut as a garbage collector: lime hi-vis vest with silver reflective bands over navy work clothes, orange cap, yellow work gloves, brown boots.",
         "roasted_medic": "Roasted peanut as a medic: teal scrubs, white vest with a green first-aid cross front and back, stethoscope, headband, blue gloves.",
         "roasted_miami": "Roasted peanut as a 1980s Miami detective: pastel teal jacket with pushed-up sleeves over a pink tee, white pants, loafers without socks, aviator shades.",
         "roasted_riot": "Roasted peanut as a riot officer: black helmet with a clear visor and neck guard, chest and back plates, shoulder and knee pads; clear shield, baton, radio.",
         "brain": "The Brain, from the comic From the Brain of Michael Collins: Michael's brain in a jar, pink with round glasses, floating in sloshing fluid, on a professor in a red plaid flannel shirt. Computer scientist, dungeon master, lore expert; fact-checks everything.",
         "pub": "Pub, from the comic From the Brain of Michael Collins: bald, a full dark beard and one gold earring, in a navy jacket, shorts and sandals. An expat in Sayulita, Mexico, who runs a B&B on the beach from his bitcoin winnings; always smoking a joint and talking cryptography.",
         "pub_firefighter": "Pub as a firefighter: a red helmet with 23 on its shield, red braces over a T-shirt, turnout trousers with reflective bands, striped boots and a hose coil on his back. 25 clips of his own (hose, extinguisher, ladder, pole, axe, victory dance), and a golden halo in two of them.",
         "pub_xmas_firefighter": "Pub as a Christmas firefighter: the same turnout gear under a Santa-trimmed helmet with string lights, a green T-shirt, and a wrapped present he spins on one finger. 25 clips of his own, and a golden halo in two of them.",
         "capybara": "Yuzu, a calm capybara: warm brown barrel body, big blunt muzzle, small round ears. Chills, soaks in the hot spring with a towel on its head, balances a yuzu, snacks on watermelon and nods off.",
         "blue": "Vox's main character: an American pit bull terrier with a blue nose, a blue-grey coat, white blaze, chest and paws, rose ears and an orange collar."}

# One character in several outfits: the page shows the family once, and clicking it offers the
# outfits. The first is the one you get by clicking the family; every member keeps its own model.
FAMILIES = {
    "peanut": ("Peanut", [("peanut", "Classic"), ("roasted_army", "Army"), ("roasted_cook", "Fry cook"), ("roasted_garbage", "Garbage collector"),
                          ("roasted_medic", "Medic"), ("roasted_miami", "Miami Travis"), ("roasted_riot", "Riot")]),
    "agent": ("Agent", [("agent_buzz", "Buzz cut"), ("agent_bun", "Bun"), ("agent_shaved", "Shaved head")]),
    "senator": ("Senator", [("senator", "Blue tie"), ("senator_glasses", "Glasses"), ("senator_plum", "Plum suit"), ("senator_bob", "Silver bob"),
                            ("senator_tan", "Tan suit")]),
    "representative": ("Representative", [("representative", "Burgundy blazer"), ("rep_beard", "Beard"), ("rep_cream", "Cream blazer"),
                                          ("rep_open_collar", "Open collar"), ("rep_ginger", "Ponytail")]),
    "pub": ("Pub", [("pub", "Classic"), ("pub_firefighter", "Firefighter"), ("pub_xmas_firefighter", "Christmas firefighter")]),
    "riot": ("Riot officer", [("riot_a", "A"), ("riot_b", "B")]),
    "rally": ("Rally-goer", [("rally_hat", "Bucket hat"), ("rally_sign", "Sign")]),
}
# the cat family (tools/assets/build_cats.py): names, outfits and looks come from its builder
sys.path.insert(0, str(Path(__file__).resolve().parent))
import build_cats  # noqa: E402

for _entry in build_cats.CATS:
    _spec = build_cats.spec_for(_entry)
    GROUPS[_spec["name"]] = "Animals"
    NAMES[_spec["name"]] = _spec["label"]
    ABOUT[_spec["name"]] = _spec["note"]
# the cats differ by coat; their outfits are wearables now (build_outfits.py)
FAMILIES["cat"] = ("Cat", [(e[0], "Classic" if e[0] == "cat" else build_cats.COAT_NAMES[e[3]]) for e in build_cats.CATS])
FAMILY_OF = {cid: (fid, fname, outfit, i) for fid, (fname, members) in FAMILIES.items() for i, (cid, outfit) in enumerate(members)}

chars = []
for p in sorted((ROOT / "assets/portraits").glob("*.png")):
    cid = p.stem
    if not (ROOT / f"assets/models/{cid}.glb").exists():
        continue
    c = cast.get(cid)
    name = NAMES.get(cid) or (c["name"] if c else cid.replace("roasted_", "").replace("_", " ").capitalize())
    group = GROUPS.get(cid) or ("Roast" if cid.startswith("roasted_") else "Cast")
    chars.append({
        "id": cid,
        "name": name,
        "group": group,
        "model": f"models/{cid}.glb",
        "portrait": f"portraits/{cid}.png",
        "about": ABOUT.get(cid) or (c or {}).get("note", ""),
    })
    if cid in FAMILY_OF:
        fid, fname, outfit, _ = FAMILY_OF[cid]
        chars[-1].update(family=fid, family_name=fname, outfit=outfit)
        if fid == "cat":
            chars[-1]["coat"] = outfit
# a family sits in its first member's group (the roasted peanuts with the peanut)
first = {c["family"]: c["group"] for c in chars if c.get("family") and FAMILY_OF[c["id"]][3] == 0}
for c in chars:
    if c.get("family"):
        c["group"] = first[c["family"]]
order = {"Main": -1, "Cast": 0, "Roast": 1, "Animals": 2}
# families stay together, in their own order, under the family's name
chars.sort(key=lambda c: (c["id"] != MAIN, order[c["group"]], c.get("family_name", c["name"]), FAMILY_OF.get(c["id"], (0, 0, 0, 0))[3]))

src = (ROOT / "bins/vox-avatar/src/character/wardrobe.rs").read_text()
body = src[src.index("pub const ITEMS"):]
body = body[:body.index("];")]
items = []
for m in re.finditer(r'it\(\s*"([^"]+)",\s*"([^"]+)",\s*Slot::(\w+),\s*"([^"]+)",?\s*\)', body):
    iid, label, slot, file = m.groups()
    items.append({"id": iid, "label": label, "slot": slot.lower(), "file": file})

(ROOT / "data/characters.json").write_text(json.dumps({"characters": chars}, indent=1) + "\n")
(ROOT / "data/wardrobe.json").write_text(json.dumps({"items": items}, indent=1) + "\n")
print(f"{len(chars)} characters, {len(items)} wardrobe items")
