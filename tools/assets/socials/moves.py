"""Every social emote, in the order the Emotes screen lists them.

Every move is our own. The list of things people do comes from the socials MUDs have had since
DikuMUD; none of their text is here (docs/design/socials.md).
"""
from . import base, talk, feelings, body, play, others  # noqa: F401  (each adds its moves)

ALL = base.ALL
GROUPS = list(dict.fromkeys(m["group"] for m in ALL))
