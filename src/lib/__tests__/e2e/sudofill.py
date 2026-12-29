"""The sudo password pill in a real (headless) browser with the backend mocked: it shows in the right terminal without
taking the focus, both buttons and the shortcut answer it once and leave the focus in the terminal, it sits clear of
the port offer in both themes, a disconnect clears it, and a detached window asks for it and answers the shortcut.

    pnpm dev &
    python3 src/lib/__tests__/e2e/sudofill.py [chromium-executable] [url] [screenshot-prefix]
"""
import asyncio, os, sys
from playwright.async_api import async_playwright

HERE = os.path.dirname(os.path.abspath(__file__))
EXE = sys.argv[1] if len(sys.argv) > 1 else None
URL = sys.argv[2] if len(sys.argv) > 2 else "http://127.0.0.1:1420/"
PREFIX = sys.argv[3] if len(sys.argv) > 3 else None
failures = []

# One saved SSH host with a saved login, and a record of every call about a sudo offer or typed input.
MOCK = """
window.__calls = [];
const rec = (id, data) => ({ id, rev: 1, updated_at: 1, deleted: false, data });
const PANE = { id: 'moved-1', target: { kind: 'host', hostId: 'h1' }, attach: true };
window.__invoke = async (cmd, args) => {
  if (args && args.paneId) window.__pane = args.paneId;
  if (cmd === 'list_hosts') return [rec('h1', { label: 'web-1', hostname: '10.0.0.1', port: 22, identity_id: 'idn', group: '', tags: [], notes: '' })];
  if (cmd === 'list_identities') return [rec('idn', { label: 'ali', username: 'ali', auth: { method: 'agent' } })];
  if (cmd === 'sudo_fill_status') return { enabled: !!window.__sudoOn };
  if (cmd === 'sudo_fill_set_enabled') return { enabled: (window.__sudoOn = args.enabled) };
  if (cmd.startsWith('sudo_')) window.__calls.push([cmd, args]);
  if (cmd === 'sudo_offer') return { id: 9, user: null, login: 'ali', repeat: false };
  if (cmd === 'sudo_fill' && window.__reauth && args.masterPassword !== 'master') throw args.masterPassword ? { code: 'wrong_password', message: 'Wrong master password.' } : { code: 'reauth_required', message: 'ask' };
  if (cmd === 'sudo_fill' || cmd === 'sudo_dismiss') return null;
  if (cmd === 'terminal_incoming' && window.__TAURI_INTERNALS__.metadata.currentWindow.label === 'term-1') return [{ pane_id: PANE.id, info: { title: 'web-1', pane: PANE } }];
  if (cmd === 'terminal_attach') return { total: 0, replayed: 0, truncated: false, alt_screen: false, status: { kind: 'connected' } };
  return undefined;
};
"""


def check(name, ok, detail=""):
    print(("PASS " if ok else "FAIL ") + name + (f"  [{detail}]" if detail and not ok else ""))
    if not ok:
        failures.append(name)


async def page(b, prefs=None, label=None, path=""):
    pg = await b.new_page(viewport={"width": 1400, "height": 900})
    pg.errors = []
    pg.on("pageerror", lambda e: pg.errors.append(str(e)))
    await pg.add_init_script(MOCK)
    await pg.add_init_script(path=os.path.join(HERE, "mock.js"))
    if label:
        await pg.add_init_script(f"window.__TAURI_INTERNALS__.metadata.currentWindow.label = '{label}';")
    await pg.goto(URL)
    await pg.evaluate("(p) => { localStorage.clear(); localStorage.setItem('sshvault.prefs.v1', JSON.stringify(p)); }", prefs or {})
    await pg.goto(URL + path)
    await pg.wait_for_timeout(3500)
    return pg


async def connected(b, prefs=None):
    pg = await page(b, prefs)
    await pg.get_by_text("web-1", exact=True).first.dblclick(position={"x": 8, "y": 8})  # the hover buttons cover the middle
    await pg.wait_for_timeout(1500)
    await pg.click(".xterm")
    await pg.wait_for_timeout(300)
    return pg


async def offer(pg, oid, user="ali", repeat=False, window="main"):
    o = None if oid is None else {"id": oid, "user": user, "login": "ali", "repeat": repeat}
    await pg.evaluate("([o, w]) => window.__emit('sudo:offer', { pane_id: window.__pane, window: w, offer: o })", [o, window])
    await pg.wait_for_timeout(700)  # an offer cannot be accepted in its first half second


pill = lambda pg: pg.locator("[data-testid=sudo-offer]")
in_terminal = lambda pg: pg.evaluate("document.activeElement?.classList.contains('xterm-helper-textarea') ?? false")
calls = lambda pg, cmd: pg.evaluate("(c) => window.__calls.filter(([n]) => n === c).map(([, a]) => [a.paneId === window.__pane, a.offerId ?? null])", cmd)
typed = lambda pg: pg.evaluate("window.__sent.length")


async def main():
    async with async_playwright() as p:
        b = await p.chromium.launch(executable_path=EXE) if EXE else await p.chromium.launch()

        for theme in ["dark", "light"]:
            pg = await connected(b, {"appTheme": theme})
            check(f"{theme}: no pill before sudo asks", await pill(pg).count() == 0)
            await offer(pg, 1)
            text = " ".join((await pill(pg).inner_text()).split())
            check(f"{theme}: the pill names the host and the account", "A sudo prompt is showing. Send ali's saved password for web-1?" in text and "Only if you just ran sudo here." in text, text)
            check(f"{theme}: appearing does not take the focus", await in_terminal(pg))

            # A port announced in the same session: both offers are on screen.
            await pg.evaluate("window.__deliver(Array.from(new TextEncoder().encode('Listening on http://0.0.0.0:3000\\r\\n')))")
            await pg.wait_for_timeout(600)
            port = pg.locator("[data-testid=port-offer]")
            check(f"{theme}: the port offer shows too", await port.count() == 1)
            if await port.count() == 1:
                a, c = await pill(pg).bounding_box(), await port.bounding_box()
                check(f"{theme}: the two do not overlap", a["y"] + a["height"] <= c["y"], (a, c))
            if PREFIX:
                await pg.screenshot(path=f"{PREFIX}-{theme}.png")

            sent = await typed(pg)
            await pill(pg).get_by_role("button", name="Fill password").click()
            await pg.wait_for_timeout(300)
            check(f"{theme}: the button fills this pane's offer once", await calls(pg, "sudo_fill") == [[True, 1]], await calls(pg, "sudo_fill"))
            check(f"{theme}: the pill goes away", await pill(pg).count() == 0)
            check(f"{theme}: the focus is back in the terminal", await in_terminal(pg))

            await offer(pg, 2, repeat=True)
            check(f"{theme}: a second prompt warns", "The saved password may be wrong." in await pill(pg).inner_text())
            await pill(pg).get_by_role("button", name="Dismiss").click()
            await pg.wait_for_timeout(300)
            check(f"{theme}: dismiss tells the backend", await calls(pg, "sudo_dismiss") == [[True, 2]], await calls(pg, "sudo_dismiss"))
            check(f"{theme}: dismiss hides it and gives the focus back", await pill(pg).count() == 0 and await in_terminal(pg))
            check(f"{theme}: nothing was typed into the session by any of it", await typed(pg) == sent)
            check(f"{theme}: no page errors", not pg.errors, pg.errors)
            await pg.close()

        pg = await connected(b)
        await offer(pg, 1, window="term-1")
        check("another window's event is ignored", await pill(pg).count() == 0)
        await offer(pg, 3, user=None)
        check("without a user in the prompt it still says whose it sends", "Send ali's saved password" in " ".join((await pill(pg).inner_text()).split()))
        sent = await typed(pg)
        await pg.keyboard.press("Control+Shift+Y")
        await pg.wait_for_timeout(300)
        check("the shortcut fills it", await calls(pg, "sudo_fill") == [[True, 3]], await calls(pg, "sudo_fill"))
        await pg.keyboard.press("Control+Shift+Y")
        await pg.wait_for_timeout(300)
        check("and does nothing once there is no offer", len(await calls(pg, "sudo_fill")) == 1)
        check("the shortcut types nothing into the session", await typed(pg) == sent)

        # The first fill asks for the master password, over the terminal, and gives the keyboard back.
        await pg.evaluate("window.__reauth = true")
        await offer(pg, 5)
        await pg.keyboard.press("Control+Shift+Y")
        dialog = pg.get_by_role("dialog", name="Master password")
        await dialog.wait_for()
        await pg.wait_for_timeout(200)
        check("the master password dialog takes the keyboard from the terminal", await pg.evaluate("document.activeElement?.type") == "password")
        await pg.keyboard.press("Escape")
        await pg.wait_for_timeout(300)
        check("cancelling keeps the offer", await dialog.count() == 0 and await pill(pg).count() == 1 and await in_terminal(pg))
        await pg.keyboard.press("Control+Shift+Y")
        await dialog.wait_for()
        await pg.keyboard.type("nope")
        await pg.keyboard.press("Enter")
        await pg.wait_for_timeout(300)
        check("a wrong master password is asked for again", "Wrong master password." in await dialog.inner_text())
        if PREFIX:
            await pg.screenshot(path=f"{PREFIX}-master.png")
        await pg.keyboard.type("master")
        await pg.keyboard.press("Enter")
        await pg.wait_for_timeout(300)
        check("the right one fills", await dialog.count() == 0 and await pill(pg).count() == 0 and await in_terminal(pg))
        check("the master password is not typed into the session", await typed(pg) == sent)
        await pg.evaluate("window.__reauth = false")

        await offer(pg, 4)
        await pg.set_viewport_size({"width": 800, "height": 700})
        await pg.wait_for_timeout(500)
        box = await pill(pg).bounding_box()
        check("in a narrow window the pill stays on screen", box["x"] >= 0 and box["x"] + box["width"] <= 800, box)
        if PREFIX:
            await pg.screenshot(path=f"{PREFIX}-narrow.png")
        await pg.evaluate("window.__emitStatus('disconnected')")
        await pg.wait_for_timeout(500)
        check("a disconnect clears the offer", await pill(pg).count() == 0)
        check("no page errors after the disconnect", not pg.errors, pg.errors)
        await pg.close()

        # Off by default: the host form says nothing of it until it is turned on in Settings.
        pg = await page(b)

        async def host_form():
            await pg.get_by_text("web-1", exact=True).first.hover(position={"x": 8, "y": 8})
            await pg.locator("button[title=Edit]").first.click()
            await pg.locator("[role=dialog]").first.wait_for()
            await pg.wait_for_timeout(300)
            shown = await pg.locator("[data-testid=host-sudo]").count()
            await pg.keyboard.press("Escape")
            await pg.wait_for_timeout(300)
            return shown

        check("the host form has no sudo password while it is off", await host_form() == 0)
        await pg.click('button[aria-label="Settings"]')
        await pg.wait_for_timeout(400)
        await pg.fill('input[placeholder="Search…"]', "sudo")
        section = pg.locator("[data-testid=settings-sudo]")
        await section.get_by_role("button", name="Turn on sudo passwords").click()
        await pg.wait_for_timeout(300)
        check("Settings turns it on", await pg.evaluate("window.__sudoOn") is True and await section.get_by_role("button", name="Turn off sudo passwords").count() == 1)
        if PREFIX:
            await pg.screenshot(path=f"{PREFIX}-settings.png")
        await pg.click('button[aria-label="Hosts"]')
        await pg.wait_for_timeout(400)
        check("and the host form then has it", await host_form() == 1)
        check("no page errors in Settings and the form", not pg.errors, pg.errors)
        await pg.close()

        # A window that takes the terminal over asks for the offer, and has no app-wide shortcuts of its own.
        pg = await page(b, label="term-1", path="detached")
        check("a detached window shows the offer it asked for", await pill(pg).count() == 1)
        await pg.click(".xterm")
        await pg.evaluate("window.__reauth = true")
        await pg.keyboard.press("Control+Shift+Y")
        await pg.get_by_role("dialog", name="Master password").wait_for()
        await pg.keyboard.press("Escape")
        await pg.wait_for_timeout(300)
        check("a detached window can ask for the master password", await pill(pg).count() == 1 and await in_terminal(pg))
        await pg.evaluate("window.__reauth = false; window.__calls = window.__calls.filter(([n]) => n !== 'sudo_fill')")
        await pg.keyboard.press("Control+Shift+Y")
        await pg.wait_for_timeout(300)
        check("and answers the shortcut, once", await calls(pg, "sudo_fill") == [[True, 9]], await calls(pg, "sudo_fill"))
        check("no page errors in the detached window", not pg.errors, pg.errors)
        await pg.close()
        await b.close()


asyncio.run(main())
sys.exit(1 if failures else 0)
