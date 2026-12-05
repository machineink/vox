#!/usr/bin/env python3
"""End to end in a browser: the world editor places a portal, and a second page sees it.

Needs what web_e2e.py needs, plus a world editor that can edit the yard: a directory on :7700
started with `--world yard` and the yard world started with the directory's key (so /edit can
sign in and the editor is the world's own), and the browser client built (tools/dev/build_web.sh).
It cannot run against tools/dev/play-local.sh, whose guest worlds have no sign-in: /edit sends
guests to the start page. Uses Chromium with WebGPU on SwiftShader, on a display (DISPLAY=:99
with Xvfb on a server), and needs playwright (pip install playwright; playwright install chromium).

    python3 tools/test/editor_e2e.py OUT_DIR [--base http://127.0.0.1:7700] [--own "COMMAND"]

--own runs COMMAND with the new account's name added as its last argument right after sign-up,
to make it the yard's owner (so the editor opens in Advanced mode and its previews allow the
steps below), e.g. --own "target/release/vox-directory --db dir.db --key directory.key
--world 'yard=The Yard=ws://127.0.0.1:7781/ws' --world 'limbo=Limbo=ws://127.0.0.1:7780/ws'
admin own-world yard" (the same --world list as the running directory: step 3 needs Limbo as
a destination). Without it the account must already be able to edit the yard.

The flow: sign up an account and make a character; open /edit?world=yard; hold the Portal tool,
mark a spot on the canvas and create a portal toward Limbo (or pair it with one of the
account's own portals when no world is allowed); see its row in the entity list. A second
browser context signs up another account and sees that row on its own /edit?world=yard page.
The first account then marks a box with the Box tool (a drag on the canvas), raises it twice with
ArrowUp, and fills it: the Inspector's "Filled: N changed, M left" shows N > 0. A fill drops its box,
so the box is marked again the same way and Copy takes it (the clipboard should then have solid
cells: "Copied: ..., N solid" must show N > 0), and Undo puts the filled blocks back.
The Paste tool then takes a spot (a click on a block), 90° turns the clipboard, and Paste now writes
it: "Pasted: N changed" shows N > 0. Redo turns on after the box's undo and off once the paste
lands (a paste is a new step, which clears the redo steps). Undo takes the paste back. Last, the
first account marks a spot outside the plot and the refusal's reason shows in the form.

Writes a screenshot of each step and console.log to OUT_DIR. Exits non-zero if a step fails.
With no arguments it prints this usage and exits 0; playwright is imported only for a run.
"""
import asyncio
import shlex
import subprocess
import random
import re
import sys
from pathlib import Path

GPU = ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-vulkan=swiftshader",
       "--use-webgpu-adapter=swiftshader", "--use-angle=swiftshader", "--ignore-gpu-blocklist"]
DEFAULT_BASE = "http://127.0.0.1:7700"
EDIT = "/edit?world=yard"
# the editor's entity buttons read `Portal "<name>"` (labelOf in features/editor/state.ts)
PORTAL_NAME_MAX = 32


def usage() -> None:
    print(__doc__.strip())


async def sign_up(pg, base: str, name: str) -> None:
    """Makes an account and a character through the React pages (features/home/SignIn.tsx,
    features/character/CharacterPage.tsx) and ends on the start page."""
    await pg.goto(base + "/")
    await pg.get_by_text("New account", exact=True).click()
    # Mantine puts the required mark in the label ("Name *"), so the fields are found by role
    await pg.get_by_role("textbox", name=re.compile(r"^Name")).fill(name)
    await pg.locator('input[autocomplete="new-password"]').fill("a long password")
    await pg.get_by_role("button", name="Make my account").click()
    await pg.wait_for_url("**/create", timeout=15000)
    # the first character in the cast, then save
    cast = pg.locator('[role="group"] button').first
    await cast.wait_for(state="visible", timeout=30000)
    # force: with a second client busy rendering, the page is too slow for the "stable" check
    await cast.click(force=True, timeout=90000)
    await pg.get_by_role("button", name="Save character").click(force=True, timeout=90000)
    await pg.get_by_role("status").filter(has_text="Saved").wait_for(timeout=60000)
    # the page may go on to the start page by itself after a save: let it, then go there
    await pg.wait_for_timeout(2000)
    try:
        await pg.goto(base + "/")
    except Exception:  # noqa: BLE001 - interrupted by the page's own navigation there
        await pg.wait_for_load_state()


async def open_editor(pg, base: str) -> None:
    """Opens /edit and waits until the client says it is in: the page's loading text goes away."""
    await pg.goto(base + EDIT)
    # the Center that says "Opening ..." or "Loading ..." is drawn only until the client is ready
    await pg.locator("text=/^(Opening|Loading)/").first.wait_for(state="hidden", timeout=240000)
    # the header says "live" once the world has said Ready (EditorHeader.tsx)
    await pg.get_by_text(re.compile(r"live ·")).first.wait_for(timeout=120000)
    await pg.wait_for_timeout(3000)


# The client reads the mouse and keys once a frame, and with software WebGPU a frame can take half
# a second or more: a press and release inside one frame is never seen as a press. Every press is
# held for several frames.
HOLD_MS = 3000


async def shot(pg, path: Path) -> None:
    """A screenshot, then the focus back on the game's canvas: after a screenshot the canvas sees
    no clicks until it has the focus again."""
    await pg.screenshot(path=str(path))
    await pg.wait_for_timeout(1000)
    game = pg.locator("#editor-game")
    if await game.count():
        await game.focus()


async def slow_click(pg, x: float, y: float) -> None:
    """A click held long enough for a slow frame to see it."""
    await pg.mouse.move(x, y)
    await pg.mouse.down()
    await pg.wait_for_timeout(HOLD_MS)
    await pg.mouse.up()


async def slow_key(pg, key: str) -> None:
    """A key held long enough for a slow frame to see it."""
    await pg.keyboard.down(key)
    await pg.wait_for_timeout(HOLD_MS)
    await pg.keyboard.up(key)
    await pg.wait_for_timeout(300)


async def mark_spot(pg, dx: float = 0, dy: float = 0) -> None:
    """Holds the Portal tool and clicks the canvas where the ghost shows (the canvas centre,
    offset by dx, dy pixels)."""
    # two browser contexts are open: the page in front is the one that gets the input
    await pg.bring_to_front()
    await pg.get_by_role("button", name="Portal", exact=True).click()
    await pg.locator("#editor-game").focus()
    box = await pg.locator("#editor-game").bounding_box()
    x = box["x"] + box["width"] / 2 + dx
    y = box["y"] + box["height"] / 2 + dy
    await pg.mouse.move(x, y)
    await pg.wait_for_timeout(800)
    await slow_click(pg, x, y)


async def spot_dialog(pg, dx: float = 0, dy: float = 0):
    """Marks a spot until the New portal form opens (a software-rendered frame can still miss a
    held click now and then), at most three tries; returns the form."""
    dialog = pg.get_by_role("dialog", name="New portal")
    for _ in range(3):
        await mark_spot(pg, dx, dy)
        try:
            await dialog.wait_for(state="visible", timeout=8000)
            return dialog
        except Exception:  # noqa: BLE001 - tried again below
            pass
    await dialog.wait_for(state="visible", timeout=8000)
    return dialog


async def drag_box(pg, dx: float = 40, dy: float = 40, steps: int = 8, up: float = 150) -> None:
    """Presses the mouse `up` pixels above the canvas centre (on the ground a few metres past the
    body, which the editor's view starts centred on: a box on the body is refused), drags dx, dy
    pixels in a few steps, and releases."""
    await pg.bring_to_front()
    await pg.locator("#editor-game").focus()
    box = await pg.locator("#editor-game").bounding_box()
    x = box["x"] + box["width"] / 2
    y = box["y"] + box["height"] / 2 - up
    await pg.mouse.move(x, y)
    await pg.wait_for_timeout(300)
    await pg.mouse.down()
    await pg.wait_for_timeout(HOLD_MS)
    for i in range(1, steps + 1):
        await pg.mouse.move(x + dx * i / steps, y + dy * i / steps)
        await pg.wait_for_timeout(300)
    await pg.wait_for_timeout(HOLD_MS)
    await pg.mouse.up()
    await pg.wait_for_timeout(HOLD_MS)


async def wait_until(check, what: str, timeout_s: float = 60) -> None:
    """Polls an async check until it holds. A software-rendered client answers slowly."""
    loop = asyncio.get_running_loop()
    end = loop.time() + timeout_s
    while not await check():
        if loop.time() > end:
            raise AssertionError(f"timed out waiting for {what}")
        await asyncio.sleep(0.5)


async def run(out: Path, base: str, own: str | None = None) -> None:
    from playwright.async_api import async_playwright

    out.mkdir(parents=True, exist_ok=True)
    suffix = random.randint(100, 999)
    portal = f"E2E {suffix}"
    far = f"E2E far {suffix}"
    assert len(portal) <= PORTAL_NAME_MAX and len(far) <= PORTAL_NAME_MAX
    logs: list[str] = []

    async with async_playwright() as p:
        # headed, as in web_e2e.py: headless Chromium does not put WebGPU canvases in screenshots
        b = await p.chromium.launch(args=GPU, headless=False)
        ctx1 = await b.new_context(viewport={"width": 1280, "height": 800})
        pg = await ctx1.new_page()

        def listen(page, name: str) -> None:
            page.on("console", lambda m: logs.append(f"[{name}] {m.type}: {m.text}"))
            page.on("pageerror", lambda e: logs.append(f"[{name}] pageerror: {e}"))

        listen(pg, "a")
        try:
            # 1. the editor opens for an account that may edit the yard
            await sign_up(pg, base, f"Editor {suffix}")
            if own:
                subprocess.run([*shlex.split(own), f"Editor {suffix}"], check=True)
            await open_editor(pg, base)
            await shot(pg, out / "1_editor.png")

            # 2. the Portal tool marks a spot; the New portal form opens
            dialog = await spot_dialog(pg)
            await dialog.get_by_label("Name", exact=True).fill(portal)
            await shot(pg, out / "2_spot.png")

            # 3. its destination: a world, Limbo; a pair with one of the account's own portals
            #    when no world is allowed (the form then offers no world to choose)
            await dialog.get_by_label("World", exact=True).click()
            limbo = pg.get_by_role("option", name=re.compile("limbo", re.IGNORECASE))
            if await limbo.count() and await limbo.first.is_visible():
                await limbo.first.click()
            else:
                await pg.keyboard.press("Escape")
                await dialog.get_by_label("Leads to", exact=True).click()
                await pg.get_by_role("option", name="my other portal").click()
                await dialog.get_by_label("Portal", exact=True).click()
                await pg.get_by_role("option").first.click()
            await dialog.get_by_role("button", name="Create portal").click()

            # 4. the edit is done when the form closes, and the portal's row is in the list
            await dialog.wait_for(state="detached", timeout=15000)
            row = pg.get_by_role("button", name=f'Portal "{portal}"')
            await row.wait_for(state="visible", timeout=15000)
            await shot(pg, out / "3_placed.png")

            # 5. a second account, on its own page, sees the portal
            #    (its own window, opened only for this step and closed after it: a second window
            #    takes the focus, and the first one's canvas then sees no clicks)
            ctx2 = await b.new_context(viewport={"width": 1280, "height": 800})
            other = await ctx2.new_page()
            listen(other, "b")
            await sign_up(other, base, f"Visitor {suffix}")
            await open_editor(other, base)
            await other.get_by_role("button", name=f'Portal "{portal}"').wait_for(state="visible", timeout=30000)
            await other.screenshot(path=str(out / "4_second_page.png"))
            await ctx2.close()
            await pg.bring_to_front()

            # 6. a box fill and its undo: the Box tool marks a box, ArrowUp raises it, Fill writes
            #    it (the form reports the cells changed), and Undo puts the blocks back
            await pg.get_by_role("button", name="Box", exact=True).click()
            await drag_box(pg)
            await slow_key(pg, "ArrowUp")
            await pg.wait_for_timeout(300)
            await slow_key(pg, "ArrowUp")
            await pg.wait_for_timeout(500)
            await shot(pg, out / "6_box.png")
            await pg.get_by_role("button", name="Fill", exact=True).click()
            filled = pg.get_by_text(re.compile(r"Filled:")).first
            # a software-rendered client answers slowly: the fill's answer can take a while to show
            await filled.wait_for(state="visible", timeout=60000)
            text = (await filled.inner_text()).strip()
            m = re.search(r"Filled: (\d+) changed", text)
            if not m or int(m.group(1)) <= 0:
                raise AssertionError(f"the fill changed no blocks: {text!r}")
            print("fill:", text)
            await shot(pg, out / "6_filled.png")
            # a successful fill drops its box (the Box tool goes idle and the page has no box), and
            # Copy needs a marked box: so the box is marked again from the same screen point, with the
            # same two ArrowUp presses. Whether that box then covers the filled blocks depends on the
            # view, so the solid count checked below is the test of it.
            await drag_box(pg)
            await slow_key(pg, "ArrowUp")
            await pg.wait_for_timeout(300)
            await slow_key(pg, "ArrowUp")
            await pg.wait_for_timeout(500)
            await pg.get_by_role("button", name="Copy", exact=True).click()
            copied = pg.get_by_text(re.compile(r"Copied:")).first
            await copied.wait_for(state="visible", timeout=60000)
            text = (await copied.inner_text()).strip()
            print("copy:", text)
            m = re.search(r"Copied: .*?, (\d+) solid", text)
            if not m or int(m.group(1)) <= 0:
                raise AssertionError(f"the copy has no solid cells: {text!r}")
            await shot(pg, out / "6_copied.png")
            await pg.get_by_role("button", name="Undo", exact=True).click()
            await pg.wait_for_timeout(3000)
            await shot(pg, out / "6_undone.png")
            # the undo answers with a redo step, so Redo is on; the paste below must clear it
            redo = pg.get_by_role("button", name="Redo", exact=True)
            await wait_until(redo.is_enabled, "Redo to turn on after the undo")

            # 7. a turned paste: the Paste tool takes a spot with a click on a block, 90° turns the
            #    clipboard, Paste now writes it (the form reports the cells changed), and Undo takes it back
            await pg.bring_to_front()
            await pg.get_by_role("button", name="Paste", exact=True).click()
            await pg.locator("#editor-game").focus()
            game = await pg.locator("#editor-game").bounding_box()
            # a point on the ground beside the old box (drag_box's height above the canvas centre)
            x = game["x"] + game["width"] / 2 - 120
            y = game["y"] + game["height"] / 2 - 150
            await pg.mouse.move(x, y)
            await pg.wait_for_timeout(800)
            await slow_click(pg, x, y)
            await pg.get_by_text("90°", exact=True).click()
            await pg.wait_for_timeout(500)
            await pg.get_by_role("button", name="Paste now", exact=True).click()
            # "Pasted:" shows the last fill's numbers until a paste lands (the box fill shares
            # lastFill), and a paste may write as many cells as the fill did. So the text alone
            # cannot tell them apart: wait for Redo to turn off first (a paste that changed blocks is
            # a new step, and it clears the redo steps), then read the text.
            await wait_until(redo.is_disabled, "Redo to turn off once the paste lands")
            pasted = pg.get_by_text(re.compile(r"Pasted:")).first
            await pasted.wait_for(state="visible", timeout=60000)
            text = (await pasted.inner_text()).strip()
            m = re.search(r"Pasted: (\d+) changed", text)
            if not m or int(m.group(1)) <= 0:
                raise AssertionError(f"the paste changed no blocks: {text!r}")
            print("paste:", text)
            await shot(pg, out / "7_pasted.png")
            await pg.get_by_role("button", name="Undo", exact=True).click()
            await pg.wait_for_timeout(3000)
            await shot(pg, out / "7_undone.png")

            # 8. a refusal: a portal outside the plot is refused, and the reason shows in the form
            dialog = await spot_dialog(pg, dx=60, dy=60)
            await dialog.get_by_label("Name", exact=True).fill(far)
            await dialog.get_by_label("Position x").fill("100000")
            await dialog.get_by_label("World", exact=True).click()
            await pg.get_by_role("option", name=re.compile("limbo", re.IGNORECASE)).first.click()
            await dialog.get_by_role("button", name="Create portal").click()
            reason = dialog.get_by_role("alert")
            await reason.wait_for(state="visible", timeout=15000)
            text = (await reason.inner_text()).strip()
            if not text:
                raise AssertionError("the refusal shows no reason")
            print("refusal:", text)
            await shot(pg, out / "8_refused.png")
            print("ok")
        except Exception as e:  # noqa: BLE001 - every failure is a failed run
            await shot(pg, out / "failed.png")
            print("FAILED:", e)
            (out / "console.log").write_text("\n".join(logs))
            await b.close()
            sys.exit(1)
        (out / "console.log").write_text("\n".join(logs))
        await b.close()


def main() -> None:
    args = sys.argv[1:]
    if not args or args[0] in ("-h", "--help"):
        usage()
        return
    base = DEFAULT_BASE
    if "--base" in args:
        base = args[args.index("--base") + 1]
        args = [a for i, a in enumerate(args) if i != args.index("--base") and i != args.index("--base") + 1]
    own = None
    if "--own" in args:
        i = args.index("--own")
        own = args[i + 1]
        args = args[:i] + args[i + 2:]
    asyncio.run(run(Path(args[0]), base, own))


if __name__ == "__main__":
    main()
