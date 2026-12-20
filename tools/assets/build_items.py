#!/usr/bin/env python3
"""Writes the item sources in source/items/: one prop recipe per item (boxes in a small grid) and the
palette they share. Run it from the repository root, then build the models:

    python3 tools/assets/build_items.py
    cargo run -p vox-props -- --source source/items --out data/items

The recipes are the art (a box is `(x0, y0, z0, x1, y1, z1, material, tone)`, corners inclusive); the
item rules (names, stacks, values) are in data/items.json, which a test checks against these ids."""
import json
import os

OUT = os.path.join(os.path.dirname(__file__), "..", "..", "source", "items")


def ramp(*cols):
    return [list(c) + [255] for c in cols]


MATERIALS = {
    "wood": ramp((90, 50, 20), (140, 90, 40), (190, 140, 80)),
    "leaf": ramp((40, 100, 40), (70, 150, 55), (110, 190, 80)),
    "lime": ramp((120, 150, 40), (170, 200, 70)),
    "red": ramp((140, 25, 25), (200, 45, 40), (235, 90, 80)),
    "orange": ramp((190, 90, 20), (235, 130, 35), (250, 170, 80)),
    "yellow": ramp((190, 150, 40), (230, 195, 70), (250, 225, 130)),
    "purple": ramp((80, 30, 100), (125, 55, 150)),
    "white": ramp((190, 190, 195), (225, 225, 228), (250, 250, 250)),
    "brown": ramp((70, 45, 30), (115, 75, 45), (150, 105, 65)),
    "dark": ramp((22, 22, 26), (50, 50, 58)),
    "iron": ramp((70, 72, 80), (130, 134, 145)),
    "gold": ramp((170, 120, 20), (230, 180, 40), (255, 225, 110)),
    "copper": ramp((140, 70, 35), (200, 115, 60)),
    "silver": ramp((150, 155, 165), (205, 210, 220)),
    "blue": ramp((30, 60, 140), (60, 100, 190), (110, 150, 225)),
    "green": ramp((20, 110, 70), (40, 160, 100), (90, 210, 150)),
    "glass": ramp((150, 190, 200), (200, 230, 238)),
    "bone": ramp((190, 180, 150), (230, 222, 195)),
    "leather": ramp((95, 55, 30), (140, 90, 50), (170, 120, 70)),
    "paper": ramp((200, 185, 150), (235, 225, 195)),
    "honey": ramp((200, 120, 10), (240, 170, 30)),
    "cheese": ramp((200, 150, 30), (245, 205, 70)),
    "crust": ramp((130, 80, 30), (180, 120, 50), (215, 160, 80)),
    "fish": ramp((90, 120, 150), (150, 180, 200)),
    "meat": ramp((130, 45, 40), (185, 85, 70)),
    "egg": ramp((205, 185, 150), (240, 225, 195)),
    "clay": ramp((150, 80, 55), (195, 120, 85), (225, 160, 120)),
    "coal": ramp((20, 20, 22), (48, 48, 54)),
    "cloth": ramp((150, 120, 80), (190, 160, 110), (215, 190, 140)),
    "glow": ramp((255, 190, 70), (255, 235, 150)),
}

ITEMS = {}


def item(id_, name, group, size, boxes, tags=()):
    ITEMS[id_] = (name, group, size, boxes, list(tags))


def b(x0, y0, z0, x1, y1, z1, m, t=1):
    return (x0, y0, z0, x1, y1, z1, m, t)


def ring(x0, y, z0, x1, z1, m, t=1, y1=None):
    """The four walls of a hollow rectangle, `y` to `y1`."""
    y1 = y if y1 is None else y1
    return [b(x0, y, z0, x1, y1, z0, m, t), b(x0, y, z1, x1, y1, z1, m, t),
            b(x0, y, z0 + 1, x0, y1, z1 - 1, m, t), b(x1, y, z0 + 1, x1, y1, z1 - 1, m, t)]


# ---- crops and food
item("wheat", "Wheat", "crop", (7, 10, 7), [b(3, 0, 3, 3, 7, 3, "yellow", 0), b(2, 7, 2, 4, 9, 4, "yellow", 2), b(3, 5, 2, 3, 6, 2, "yellow", 1)])
item("carrot", "Carrot", "crop", (5, 10, 5), [b(2, 0, 2, 2, 2, 2, "orange", 0), b(1, 3, 1, 3, 6, 3, "orange", 1), b(2, 7, 2, 2, 9, 2, "leaf", 1)])
item("potato", "Potato", "crop", (8, 5, 6), [b(1, 0, 1, 6, 3, 4, "brown", 1), b(2, 4, 2, 5, 4, 3, "brown", 2)])
item("tomato", "Tomato", "crop", (7, 7, 7), [b(1, 0, 1, 5, 4, 5, "red", 1), b(2, 5, 2, 4, 5, 4, "leaf", 1), b(3, 6, 3, 3, 6, 3, "leaf", 0)])
item("pumpkin", "Pumpkin", "crop", (10, 8, 10), [b(1, 0, 1, 8, 5, 8, "orange", 1), b(4, 0, 0, 5, 5, 9, "orange", 0), b(4, 6, 4, 5, 7, 5, "leaf", 0)])
item("cabbage", "Cabbage", "crop", (8, 7, 8), [b(1, 0, 1, 6, 3, 6, "green", 1), b(2, 4, 2, 5, 5, 5, "green", 2), b(3, 6, 3, 4, 6, 4, "green", 2)])
item("corn", "Corn", "crop", (6, 12, 6), [b(2, 0, 2, 3, 8, 3, "yellow", 1), b(1, 0, 1, 4, 2, 4, "leaf", 1), b(2, 9, 2, 3, 10, 3, "leaf", 0)])
item("beet", "Beet", "crop", (6, 9, 6), [b(2, 0, 2, 3, 1, 3, "purple", 0), b(1, 2, 1, 4, 5, 4, "purple", 1), b(2, 6, 2, 3, 8, 3, "leaf", 1)])
item("onion", "Onion", "crop", (7, 8, 7), [b(1, 0, 1, 5, 4, 5, "yellow", 2), b(2, 5, 2, 4, 6, 4, "yellow", 1), b(3, 7, 3, 3, 7, 3, "leaf", 1)])
item("apple", "Apple", "fruit", (7, 7, 7), [b(1, 0, 1, 5, 5, 5, "red", 1), b(1, 3, 1, 1, 4, 2, "red", 2), b(3, 6, 3, 3, 6, 3, "wood", 0), b(4, 6, 3, 4, 6, 3, "leaf", 1)])
item("pear", "Pear", "fruit", (7, 9, 7), [b(1, 0, 1, 5, 3, 5, "lime", 1), b(2, 4, 2, 4, 6, 4, "lime", 1), b(3, 7, 3, 3, 7, 3, "wood", 0), b(4, 7, 3, 4, 7, 3, "leaf", 1)])
item("berries", "Berries", "fruit", (8, 3, 8), [b(1, 0, 1, 6, 0, 6, "leaf", 1), b(1, 1, 1, 2, 2, 2, "purple", 1), b(4, 1, 2, 5, 2, 3, "purple", 0), b(2, 1, 4, 3, 2, 5, "purple", 1)])
item("mushroom", "Mushroom", "crop", (7, 7, 7), [b(2, 0, 2, 4, 3, 4, "white", 2), b(0, 4, 0, 6, 5, 6, "red", 1), b(1, 6, 1, 5, 6, 5, "red", 1), b(3, 6, 3, 3, 6, 3, "white", 2)])
item("bread", "Bread", "food", (12, 6, 7), [b(0, 0, 0, 11, 3, 6, "crust", 1), b(1, 4, 1, 10, 4, 5, "crust", 2), b(3, 4, 1, 3, 4, 5, "crust", 0), b(6, 4, 1, 6, 4, 5, "crust", 0), b(9, 4, 1, 9, 4, 5, "crust", 0)])
item("egg", "Egg", "food", (5, 7, 5), [b(2, 0, 2, 2, 0, 2, "egg", 1), b(1, 1, 1, 3, 4, 3, "egg", 1), b(2, 5, 2, 2, 5, 2, "egg", 0)])
item("honey", "Honey", "food", (7, 8, 7), [b(1, 0, 1, 5, 5, 5, "honey", 0), b(1, 3, 1, 1, 4, 2, "honey", 1), b(1, 6, 1, 5, 6, 5, "wood", 1)])
item("cheese", "Cheese", "food", (9, 4, 8), [b(0, 0, 0, 8, 3, 1, "cheese", 1), b(0, 0, 2, 6, 3, 3, "cheese", 1), b(0, 0, 4, 4, 3, 5, "cheese", 1), b(0, 0, 6, 2, 3, 7, "cheese", 1), b(3, 3, 0, 3, 3, 0, "cheese", 0), b(2, 3, 3, 2, 3, 3, "cheese", 0)])
item("fish", "Fish", "food", (12, 6, 4), [b(2, 1, 1, 8, 3, 2, "fish", 1), b(9, 1, 1, 10, 2, 2, "fish", 1), b(0, 1, 1, 1, 3, 2, "fish", 0), b(4, 4, 1, 5, 4, 2, "fish", 0), b(10, 2, 3, 10, 2, 3, "dark", 0)])
item("meat", "Meat", "food", (10, 7, 5), [b(0, 2, 2, 3, 2, 2, "bone", 1), b(4, 0, 1, 8, 4, 3, "meat", 1), b(5, 4, 2, 7, 4, 2, "meat", 0)])
item("pie", "Pie", "food", (10, 5, 10), [b(0, 0, 0, 9, 0, 9, "clay", 1), b(1, 1, 1, 8, 2, 8, "crust", 1), b(2, 3, 2, 7, 3, 7, "crust", 2), b(4, 3, 4, 5, 3, 5, "crust", 0)])


# ---- seeds: a sack with a coloured patch
def seeds(id_, name, mat, t):
    item(id_, name, "seed", (6, 7, 5), [b(1, 0, 1, 4, 4, 3, "white", 1), b(2, 5, 2, 3, 5, 2, "brown", 1), b(2, 2, 0, 3, 3, 0, mat, t), b(1, 4, 1, 4, 4, 3, mat, t)])


seeds("wheat_seed", "Wheat seeds", "yellow", 1)
seeds("carrot_seed", "Carrot seeds", "orange", 1)
seeds("tomato_seed", "Tomato seeds", "red", 1)
seeds("pumpkin_seed", "Pumpkin seeds", "green", 1)

# ---- what animals give
item("wool", "Wool", "animal", (8, 6, 8), [b(1, 0, 1, 6, 0, 6, "white", 1), b(1, 1, 1, 6, 2, 6, "white", 2), b(2, 3, 2, 5, 4, 5, "white", 2), b(3, 5, 3, 4, 5, 4, "white", 1)])
item("feather", "Feather", "animal", (4, 12, 3), [b(1, 0, 1, 1, 5, 1, "bone", 1), b(0, 3, 1, 2, 10, 1, "white", 2), b(1, 11, 1, 1, 11, 1, "white", 1)])
item("milk", "Milk", "animal", (5, 9, 5), [b(1, 0, 1, 3, 5, 3, "white", 2), b(2, 6, 2, 2, 7, 2, "white", 2), b(1, 8, 1, 3, 8, 3, "blue", 1)])
item("leather", "Leather", "animal", (10, 3, 10), [b(1, 0, 1, 8, 0, 8, "leather", 1), b(0, 0, 3, 0, 0, 6, "leather", 1), b(9, 0, 3, 9, 0, 5, "leather", 1), b(3, 1, 3, 6, 1, 6, "leather", 2)])
item("bone", "Bone", "animal", (12, 4, 4), [b(2, 1, 1, 9, 2, 2, "bone", 1), b(0, 0, 0, 2, 3, 3, "bone", 1), b(9, 0, 0, 11, 3, 3, "bone", 1)])
item("scute", "Scute", "animal", (8, 3, 8), [b(2, 0, 0, 5, 1, 7, "green", 0), b(0, 0, 2, 7, 1, 5, "green", 0), b(3, 2, 3, 4, 2, 4, "green", 1)])

# ---- farm tools
item("hoe", "Hoe", "tool", (6, 14, 3), [b(1, 0, 1, 1, 12, 1, "wood", 1), b(1, 12, 1, 5, 12, 1, "iron", 1), b(5, 10, 1, 5, 11, 1, "iron", 1)])
item("shears", "Shears", "tool", (8, 10, 2), [b(2, 0, 0, 2, 3, 0, "wood", 1), b(5, 0, 0, 5, 3, 0, "wood", 1), b(2, 4, 0, 2, 9, 0, "iron", 1), b(5, 4, 0, 5, 9, 0, "iron", 1), b(3, 4, 0, 4, 4, 0, "iron", 0)])
item("bucket", "Bucket", "tool", (8, 9, 8), [b(1, 0, 1, 6, 0, 6, "wood", 1)] + ring(1, 1, 1, 6, 6, "wood", 1, 5) + ring(1, 2, 1, 6, 6, "iron", 0) + [b(1, 6, 3, 1, 7, 4, "iron", 1), b(6, 6, 3, 6, 7, 4, "iron", 1), b(1, 8, 3, 6, 8, 4, "iron", 1)])
item("scythe", "Scythe", "tool", (10, 14, 3), [b(1, 0, 1, 1, 12, 1, "wood", 1), b(1, 12, 1, 7, 12, 1, "iron", 1), b(6, 11, 1, 8, 11, 1, "iron", 1)])
item("watering_can", "Watering can", "tool", (12, 9, 6), [b(1, 0, 1, 6, 5, 4, "blue", 1), b(7, 2, 2, 9, 2, 2, "blue", 1), b(10, 2, 2, 10, 3, 2, "blue", 0), b(1, 6, 2, 5, 6, 2, "blue", 0)])
item("basket", "Basket", "tool", (10, 8, 10), [b(1, 0, 1, 8, 0, 8, "wood", 2)] + ring(1, 1, 1, 8, 8, "wood", 1, 3) + [b(1, 4, 4, 1, 6, 5, "wood", 2), b(8, 4, 4, 8, 6, 5, "wood", 2), b(1, 7, 4, 8, 7, 5, "wood", 2)])
item("sack", "Sack", "tool", (8, 9, 6), [b(1, 0, 1, 6, 5, 4, "cloth", 1), b(2, 6, 1, 5, 7, 4, "cloth", 1), b(2, 7, 1, 5, 7, 4, "wood", 0), b(1, 8, 1, 6, 8, 4, "cloth", 2)])
item("lead", "Lead", "tool", (9, 6, 2), [b(1, 0, 1, 4, 0, 1, "leather", 1), b(1, 1, 1, 1, 4, 1, "leather", 1), b(4, 1, 1, 4, 4, 1, "leather", 1), b(1, 4, 1, 4, 4, 1, "leather", 1), b(5, 0, 1, 8, 0, 1, "leather", 1), b(4, 2, 1, 4, 2, 1, "iron", 1)])

# ---- craft tools
item("axe", "Axe", "tool", (9, 13, 3), [b(3, 0, 1, 3, 11, 1, "wood", 1), b(4, 9, 0, 6, 11, 2, "iron", 0), b(7, 8, 0, 7, 12, 2, "iron", 1)])
item("pickaxe", "Pickaxe", "tool", (12, 13, 3), [b(5, 0, 1, 5, 10, 1, "wood", 1), b(1, 10, 1, 10, 10, 1, "iron", 1), b(0, 9, 1, 0, 10, 1, "iron", 0), b(11, 9, 1, 11, 10, 1, "iron", 0)])
item("shovel", "Shovel", "tool", (5, 14, 3), [b(1, 0, 1, 3, 3, 1, "iron", 1), b(2, 4, 1, 2, 12, 1, "wood", 1), b(1, 13, 1, 3, 13, 1, "wood", 0)])
item("hammer", "Hammer", "tool", (7, 12, 3), [b(3, 0, 1, 3, 8, 1, "wood", 1), b(1, 9, 0, 6, 11, 2, "iron", 1), b(1, 9, 0, 1, 11, 2, "iron", 0)])
item("saw", "Saw", "tool", (14, 6, 2), [b(0, 0, 0, 1, 5, 1, "wood", 1), b(2, 1, 0, 13, 4, 0, "iron", 1)] + [b(x, 0, 0, x, 0, 0, "iron", 0) for x in (2, 4, 6, 8, 10, 12)])
item("fishing_rod", "Fishing rod", "tool", (13, 11, 3), [b(i, i, 1, i + 1, i, 1, "wood", 1) for i in range(10)] + [b(11, 9, 1, 11, 9, 1, "wood", 0), b(11, 3, 1, 11, 8, 1, "white", 1), b(11, 2, 1, 11, 2, 1, "iron", 1)])
item("knife", "Knife", "tool", (4, 10, 2), [b(1, 0, 0, 2, 3, 1, "wood", 1), b(0, 4, 0, 3, 4, 0, "iron", 0), b(1, 5, 0, 2, 9, 0, "iron", 1)])
item("lantern", "Lantern", "tool", (7, 10, 7), [b(1, 0, 1, 5, 0, 5, "iron", 0), b(2, 1, 2, 4, 5, 4, "glow", 1), b(1, 1, 1, 1, 5, 1, "iron", 0), b(5, 1, 1, 5, 5, 1, "iron", 0), b(1, 1, 5, 1, 5, 5, "iron", 0), b(5, 1, 5, 5, 5, 5, "iron", 0), b(1, 6, 1, 5, 6, 5, "iron", 0), b(2, 7, 2, 4, 7, 4, "iron", 0), b(2, 8, 3, 2, 9, 3, "iron", 1), b(4, 8, 3, 4, 9, 3, "iron", 1), b(2, 9, 3, 4, 9, 3, "iron", 1)])

# ---- materials
item("stick", "Stick", "material", (3, 10, 3), [b(1, 0, 1, 1, 9, 1, "wood", 1), b(2, 4, 1, 2, 4, 1, "wood", 0), b(0, 6, 1, 0, 6, 1, "wood", 1)])
item("rope", "Rope", "material", (8, 3, 8), ring(1, 0, 1, 6, 6, "brown", 2, 1) + [b(2, 2, 1, 5, 2, 1, "brown", 1), b(7, 0, 3, 7, 0, 3, "brown", 2)])
item("cloth", "Cloth", "material", (10, 4, 8), [b(0, 0, 0, 9, 1, 7, "blue", 1), b(1, 2, 1, 8, 2, 6, "blue", 2), b(2, 3, 2, 7, 3, 5, "blue", 1)])
item("thread", "Thread", "material", (6, 7, 6), [b(1, 0, 1, 4, 0, 4, "wood", 2), b(1, 1, 1, 4, 5, 4, "red", 1), b(1, 6, 1, 4, 6, 4, "wood", 2)])
item("clay_brick", "Clay brick", "material", (10, 5, 6), [b(0, 0, 0, 9, 3, 5, "clay", 1), b(1, 4, 1, 8, 4, 4, "clay", 2)])
item("ingot_iron", "Iron ingot", "material", (10, 4, 6), [b(0, 0, 0, 9, 1, 5, "iron", 0), b(1, 2, 1, 8, 2, 4, "iron", 1)])
item("ingot_copper", "Copper ingot", "material", (10, 4, 6), [b(0, 0, 0, 9, 1, 5, "copper", 0), b(1, 2, 1, 8, 2, 4, "copper", 1)])
item("coal", "Coal", "material", (8, 6, 8), [b(1, 0, 1, 4, 2, 4, "coal", 0), b(4, 0, 3, 6, 3, 6, "coal", 0), b(2, 3, 2, 3, 3, 3, "coal", 1), b(5, 4, 4, 5, 4, 4, "coal", 1)])
item("flour", "Flour", "material", (8, 8, 6), [b(1, 0, 1, 6, 5, 4, "white", 2), b(2, 6, 2, 5, 6, 3, "white", 1), b(2, 7, 2, 5, 7, 3, "brown", 1), b(3, 2, 0, 4, 3, 0, "brown", 1)])
item("salt", "Salt", "material", (6, 7, 6), [b(1, 0, 1, 4, 4, 4, "white", 2), b(1, 5, 1, 4, 5, 4, "iron", 1), b(2, 6, 2, 3, 6, 3, "iron", 0)])
item("glass_bottle", "Glass bottle", "material", (5, 10, 5), [b(1, 0, 1, 3, 5, 3, "glass", 1), b(2, 6, 2, 2, 8, 2, "glass", 1), b(2, 9, 2, 2, 9, 2, "wood", 2)])
item("candle", "Candle", "material", (5, 9, 5), [b(0, 0, 0, 4, 0, 4, "iron", 1), b(1, 1, 1, 3, 6, 3, "white", 2), b(2, 7, 2, 2, 7, 2, "dark", 0), b(2, 8, 2, 2, 8, 2, "glow", 1)])
item("paper", "Paper", "material", (10, 2, 8), [b(0, 0, 0, 9, 0, 7, "paper", 1), b(0, 1, 0, 2, 1, 7, "paper", 0), b(4, 1, 2, 8, 1, 2, "dark", 1), b(4, 1, 4, 7, 1, 4, "dark", 1), b(4, 1, 5, 8, 1, 5, "dark", 1)])
item("ink", "Ink", "material", (6, 7, 6), [b(1, 0, 1, 4, 4, 4, "blue", 0), b(2, 5, 2, 3, 5, 3, "blue", 0), b(2, 6, 2, 3, 6, 3, "wood", 1)])


# ---- valuables
def coin(id_, name, mat, a, c):
    item(id_, name, "valuable", (7, 3, 7), [b(2, 0, 0, 4, 1, 6, mat, a), b(1, 0, 1, 5, 1, 5, mat, a), b(0, 0, 2, 6, 1, 4, mat, a), b(3, 2, 3, 3, 2, 3, mat, c)])


coin("coin_copper", "Copper coin", "copper", 1, 0)
coin("coin_silver", "Silver coin", "silver", 1, 0)
coin("coin_gold", "Gold coin", "gold", 1, 2)


def gem(id_, name, mat):
    item(id_, name, "valuable", (7, 6, 7), [b(2, 0, 2, 4, 0, 4, mat, 0), b(1, 1, 1, 5, 2, 5, mat, 1), b(1, 3, 1, 5, 3, 5, mat, 2), b(2, 4, 2, 4, 4, 4, mat, 2), b(3, 5, 3, 3, 5, 3, mat, 2)])


gem("gem_red", "Ruby", "red")
gem("gem_blue", "Sapphire", "blue")
gem("gem_green", "Emerald", "green")
item("ring", "Ring", "valuable", (6, 2, 6), ring(1, 0, 1, 4, 4, "gold", 1) + [b(2, 1, 1, 3, 1, 1, "red", 1)])
item("amulet", "Amulet", "valuable", (8, 12, 3), [b(2, 1, 0, 5, 5, 1, "gold", 1), b(3, 2, 2, 4, 3, 2, "blue", 1), b(2, 6, 1, 2, 11, 1, "silver", 1), b(5, 6, 1, 5, 11, 1, "silver", 1), b(2, 11, 1, 5, 11, 1, "silver", 1)])
item("key", "Key", "valuable", (4, 12, 1), ring(0, 8, 8, 3, 11, "gold", 1) if False else [b(0, 8, 0, 3, 8, 0, "gold", 1), b(0, 11, 0, 3, 11, 0, "gold", 1), b(0, 9, 0, 0, 10, 0, "gold", 1), b(3, 9, 0, 3, 10, 0, "gold", 1), b(1, 1, 0, 1, 7, 0, "gold", 1), b(2, 1, 0, 3, 2, 0, "gold", 0), b(2, 4, 0, 2, 4, 0, "gold", 0)])
item("map_scroll", "Map scroll", "valuable", (10, 4, 6), [b(1, 0, 1, 8, 3, 4, "paper", 1), b(0, 0, 0, 0, 3, 5, "wood", 1), b(9, 0, 0, 9, 3, 5, "wood", 1), b(4, 0, 1, 5, 3, 4, "red", 1)])

# ---- the household
item("cup", "Cup", "household", (6, 4, 6), [b(1, 0, 1, 4, 0, 4, "clay", 1)] + ring(1, 1, 1, 4, 4, "clay", 1, 3) + [b(5, 1, 2, 5, 2, 3, "clay", 0)])
item("bowl", "Bowl", "household", (8, 3, 8), [b(1, 0, 1, 6, 0, 6, "clay", 1)] + ring(1, 1, 1, 6, 6, "clay", 1) + ring(1, 2, 1, 6, 6, "clay", 1) + ring(0, 2, 0, 7, 7, "clay", 2) + [b(2, 1, 2, 5, 1, 5, "brown", 1)])
item("pot", "Pot", "household", (9, 6, 9), [b(1, 0, 1, 7, 0, 7, "iron", 0)] + ring(1, 1, 1, 7, 7, "iron", 0, 4) + ring(1, 5, 1, 7, 7, "iron", 1) + ring(0, 5, 0, 8, 8, "iron", 1) + [b(0, 2, 3, 0, 3, 5, "iron", 1), b(8, 2, 3, 8, 3, 5, "iron", 1), b(2, 4, 2, 6, 4, 6, "brown", 1)])
item("plate", "Plate", "household", (8, 2, 8), [b(0, 0, 0, 7, 0, 7, "clay", 2)] + ring(1, 1, 1, 6, 6, "clay", 1))
item("jug", "Jug", "household", (7, 10, 7), [b(1, 0, 1, 5, 6, 5, "clay", 1), b(2, 7, 2, 4, 8, 4, "clay", 1), b(2, 9, 2, 4, 9, 4, "clay", 0), b(6, 3, 3, 6, 6, 3, "clay", 0)])
item("book", "Book", "household", (7, 4, 10), [b(0, 0, 0, 6, 0, 9, "blue", 0), b(1, 1, 1, 6, 2, 8, "white", 2), b(0, 3, 0, 6, 3, 9, "blue", 0), b(0, 1, 0, 0, 2, 9, "blue", 1)])

# ---- odds and ends
item("torch", "Torch", "tool", (5, 13, 5), [b(2, 0, 2, 2, 7, 2, "wood", 1), b(1, 8, 1, 3, 9, 3, "wood", 0), b(1, 10, 1, 3, 11, 3, "glow", 0), b(2, 12, 2, 2, 12, 2, "glow", 1)])
item("compass", "Compass", "valuable", (8, 5, 8), [b(1, 0, 0, 6, 2, 7, "gold", 1), b(0, 0, 1, 7, 2, 6, "gold", 1), b(2, 3, 2, 5, 3, 5, "white", 2), b(3, 4, 2, 3, 4, 5, "red", 1)])
item("bell", "Bell", "valuable", (8, 8, 8), [b(1, 0, 1, 6, 0, 6, "gold", 1), b(1, 1, 1, 6, 3, 6, "gold", 1), b(2, 4, 2, 5, 5, 5, "gold", 2), b(3, 6, 3, 4, 6, 4, "gold", 2), b(3, 7, 3, 4, 7, 4, "gold", 1)])
item("whistle", "Whistle", "tool", (10, 4, 3), [b(0, 0, 0, 7, 2, 2, "wood", 2), b(8, 0, 0, 9, 1, 2, "wood", 1), b(4, 2, 0, 5, 2, 2, "dark", 0), b(0, 3, 1, 0, 3, 1, "brown", 1)])

# ---- weapons, ammo and potions
item("iron_sword", "Iron sword", "weapon", (4, 13, 2), [b(1, 4, 0, 2, 11, 0, "iron", 1), b(1, 12, 0, 1, 12, 0, "iron", 0), b(0, 3, 0, 3, 3, 0, "iron", 0), b(1, 0, 0, 2, 2, 0, "wood", 1)])
item("hunting_bow", "Hunting bow", "weapon", (5, 13, 2), [b(3, 0, 0, 4, 0, 0, "wood", 1), b(2, 1, 0, 3, 2, 0, "wood", 1), b(1, 3, 0, 2, 4, 0, "wood", 1), b(0, 5, 0, 1, 8, 0, "wood", 2), b(1, 9, 0, 2, 10, 0, "wood", 1), b(2, 11, 0, 3, 11, 0, "wood", 1), b(3, 12, 0, 4, 12, 0, "wood", 1), b(3, 1, 1, 3, 11, 1, "white", 1)])
item("arrow", "Arrow", "ammo", (3, 14, 1), [b(1, 2, 0, 1, 11, 0, "wood", 1), b(1, 12, 0, 1, 13, 0, "iron", 1), b(0, 1, 0, 0, 3, 0, "white", 1), b(2, 1, 0, 2, 3, 0, "white", 1)])
item("healing_potion", "Healing potion", "consumable", (6, 9, 6), [b(1, 0, 1, 4, 4, 4, "glass", 0), b(1, 0, 1, 4, 2, 4, "red", 1), b(2, 5, 2, 3, 6, 2, "glass", 1), b(2, 7, 2, 3, 7, 3, "wood", 2)])

# copper coins one of each is worth, and how many a slot holds (the rules; the art is above)
VALUE = {
    "wheat": 2, "carrot": 2, "potato": 2, "tomato": 3, "pumpkin": 8, "cabbage": 4, "corn": 3, "beet": 3, "onion": 2,
    "apple": 3, "pear": 3, "berries": 2, "mushroom": 3, "bread": 5, "egg": 2, "honey": 12, "cheese": 10, "fish": 6,
    "meat": 8, "pie": 15, "wheat_seed": 1, "carrot_seed": 1, "tomato_seed": 1, "pumpkin_seed": 1, "wool": 6,
    "feather": 2, "milk": 4, "leather": 10, "bone": 3, "scute": 12, "hoe": 25, "shears": 30, "bucket": 20,
    "scythe": 35, "watering_can": 25, "basket": 15, "sack": 8, "lead": 10, "axe": 30, "pickaxe": 35, "shovel": 25,
    "hammer": 25, "saw": 30, "fishing_rod": 30, "knife": 15, "lantern": 40, "stick": 1, "rope": 4, "cloth": 8,
    "thread": 3, "clay_brick": 3, "ingot_iron": 25, "ingot_copper": 20, "coal": 4, "flour": 5, "salt": 6,
    "glass_bottle": 6, "candle": 4, "paper": 3, "ink": 8, "coin_copper": 1, "coin_silver": 10, "coin_gold": 100,
    "gem_red": 120, "gem_blue": 100, "gem_green": 140, "ring": 80, "amulet": 200, "key": 25, "map_scroll": 60,
    "cup": 4, "bowl": 4, "pot": 18, "plate": 4, "jug": 10, "book": 30, "torch": 3, "compass": 70, "bell": 50,
    "whistle": 8, "iron_sword": 60, "hunting_bow": 60, "arrow": 1, "healing_potion": 25,
}
STACK = {"crop": 64, "fruit": 64, "seed": 64, "material": 64, "animal": 64, "food": 32, "tool": 1, "household": 16, "valuable": 1, "weapon": 1, "ammo": 99, "consumable": 20}
STACK_OF = {"torch": 16, "coin_copper": 99, "coin_silver": 99, "coin_gold": 99, "gem_red": 16, "gem_blue": 16, "gem_green": 16}

assert len(ITEMS) == 84, len(ITEMS)
assert set(VALUE) == set(ITEMS), set(VALUE) ^ set(ITEMS)
for _id, (_n, _g, _s, _boxes, _t) in ITEMS.items():
    for _x in _boxes:
        assert _x[7] < len(MATERIALS[_x[6]]), (_id, _x)


def main():
    os.makedirs(OUT, exist_ok=True)
    for f in os.listdir(OUT):
        if f.endswith(".json"):
            os.remove(os.path.join(OUT, f))
    pal = {"version": 1, "materials": [{"name": n, "colours": c} for n, c in MATERIALS.items()]}
    with open(os.path.join(OUT, "palette.json"), "w") as f:
        json.dump(pal, f, indent=1)
        f.write("\n")
    for id_, (name, group, size, boxes, tags) in ITEMS.items():
        ops = [{"part": {"name": f"p{i}", "from": list(x[0:3]), "to": list(x[3:6]), "mat": x[6], "tone": x[7]}} for i, x in enumerate(boxes)]
        pivot = [size[0] // 2, 0, size[2] // 2]
        xs, zs = set(), set()
        for x in boxes:
            xs.update(v // 5 - pivot[0] // 5 for v in range(x[0], x[3] + 1))
            zs.update(v // 5 - pivot[2] // 5 for v in range(x[2], x[5] + 1))
        feet = [[cx, cz] for cx in sorted(xs) for cz in sorted(zs)]
        tall = max(1, -(-(max(x[4] for x in boxes) + 1) // 5))
        doc = {
            "def": {
                "id": id_, "name": name, "tags": ["item", group] + tags, "pivot": pivot,
                "place": {"on": ["floor", "table"], "footprint": feet, "height": tall},
                "collide": "none", "palette_version": 1,
            },
            "recipe": {"version": 1, "scale": "prop", "seed": 1, "size": list(size), "ops": ops},
        }
        with open(os.path.join(OUT, f"{id_}.json"), "w") as f:
            json.dump(doc, f, indent=1)
            f.write("\n")
    rules = {"version": 1, "items": [
        {"id": i, "name": n, "group": g, "stack": STACK_OF.get(i, STACK[g]), "value": VALUE[i]}
        for i, (n, g, _s, _b, _t) in ITEMS.items()]}
    with open(os.path.join(OUT, "..", "..", "data", "items.json"), "w") as f:
        json.dump(rules, f, indent=1)
        f.write("\n")
    print(len(ITEMS), "items written to", os.path.normpath(OUT))


if __name__ == "__main__":
    main()
