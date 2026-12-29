<script lang="ts">
  import SafetySettingsSection from "./SafetySettingsSection.svelte";
  import NotifyChannelsSettings from "./NotifyChannelsSettings.svelte";
  import AiSettings from "./intelligence/AiSettings.svelte";
  import HighlightRules from "./HighlightRules.svelte";
  import specSource from "$lib/completion/specs/SOURCE.json";
  import { ChevronDown, ChevronUp, Copy, Download, ExternalLink, KeyRound, Loader2, Lock, LockKeyhole, Palette, RefreshCw, RotateCcw, Search, ShieldAlert, ShieldCheck, SquareTerminal, TerminalSquare, X } from "lucide-svelte";
  import { onMount } from "svelte";
    import { RELEASES_URL, formatSize, installHint, installUpdate, updates } from "$lib/stores/updates.svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { SHELL_SNIPPETS } from "$lib/shellintegration";
  import { ui } from "$lib/stores/ui.svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { localShells } from "$lib/stores/localshells.svelte";
  import { settings } from "$lib/stores/settings.svelte";
  import { allThemes } from "$lib/themes";
  import ThemeSwatch from "./ThemeSwatch.svelte";
  import { LOCALES, t as tr, type Key } from "$lib/i18n/index.svelte";
  import { ALWAYS_SHOWN, RAIL_GROUPS, arrange as arrangeRail, move as moveRail } from "$lib/railitems";
  import { importTheme } from "$lib/themeimport";
  import { open as openFile } from "@tauri-apps/plugin-dialog";
  import * as api from "$lib/api";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import { errorMessage, type SystemAgentStatus, type VaultSettings } from "$lib/types";
  import { ask } from "$lib/dialogs.svelte";
  import Badge from "./Badge.svelte";
  import TerminalPreview from "./TerminalPreview.svelte";

  /** Whether the system has a tray for "Keep running in the tray" (null until asked). */
  let trayAvailable = $state<boolean | null>(null);
  onMount(() => {
    void api.appWindow.trayAvailable().then((ok) => (trayAvailable = ok)).catch(() => (trayAvailable = false));
  });

  async function resetAppearance() {
    if (await ask("Put the theme, font, cursor, scrollback and density back to their defaults? Shortcuts and imported themes stay.", { title: "Reset appearance", confirm: "Reset" })) settings.resetAppearance();
  }

  async function resetAll() {
    if (await ask("Reset every setting on this computer to its default? Your custom shortcuts and imported colour themes are removed too.", { title: "Reset all settings", confirm: "Reset everything", danger: true })) settings.reset();
  }

  const CATEGORIES = [
    { id: "appearance", label: "Appearance" },
    { id: "terminal", label: "Terminal" },
    { id: "connections", label: "Connections" },
    { id: "safety", label: "Safety" },
    { id: "integrations", label: "Integrations" },
    { id: "updates", label: "Updates" },
    { id: "advanced", label: "Advanced" },
  ] as const;
  type Category = (typeof CATEGORIES)[number]["id"];
  let activeCategory = $state<Category>("appearance");
  // svelte-ignore state_referenced_locally
  let searchQuery = $state(ui.settingsQuery);
  // From the command palette: open with a setting already searched for. Taken once, then cleared.
  $effect(() => {
    if (ui.settingsQuery) {
      searchQuery = ui.settingsQuery;
      ui.settingsQuery = "";
    }
  });

  /** While searching, every category's matching sections show at once. */
  function visible(category: Category, keywords: string): boolean {
    const q = searchQuery.trim().toLowerCase();
    if (q) return keywords.toLowerCase().includes(q);
    return category === activeCategory;
  }

  const railName = (view: string) => tr(`rail.${view}` as Key);
  const railView = $derived(arrangeRail(RAIL_GROUPS, settings.prefs.railOrder, settings.prefs.railHidden));
  const searching = $derived(!!searchQuery.trim());

  const SIDEBAR_KEYWORDS = "sidebar rail icons labels hide show reorder order pin manage layout";
  const OPS_KEYWORDS = "alerts alert notify notification host down cpu memory disk threshold quiet hours mute monitoring history charts keep week day operations";
  const NOTIFY_KEYWORDS = "notification channels telegram bale email smtp bot token chat id messages send test monitoring alerts proxy socks socks5 blocked";
  const AI_KEYWORDS = "ai assistant artificial intelligence external provider model sub2api openai anthropic claude gemini ollama insights llm";
  const AGENT_KEYWORDS = "hardware key yubikey fido fido2 security key smart card pkcs11 token system ssh-agent agent socket ssh_auth_sock gpg 1password pageant touch";
  const TOTP_KEYWORDS = "two-factor codes totp one-time verification code authenticator 2fa mfa otp";
  const SUDO_KEYWORDS = "sudo password passwords fill autofill prompt root";
  const SMART_COMPLETION_KEYWORDS = "smart completion autocomplete auto complete suggestions suggest ghost inline tab history snippets options paths";

  // Mirrors the keyword strings each section's `visible()` guard uses, just
  // to say "no matches" when a search comes up empty.
  const ALL_KEYWORDS = [
    "terminal appearance theme colour color dark light font family size letter spacing padding contrast bold bright cursor block bar underline blink scrollback copy select clipboard osc 52 remote session log raw preview screen reader accessibility word separator double-click",
    "auto-lock inactivity lock timeout minutes",
    "update check version release install download changelog whats new",
    "layout density compact comfortable focus mode shortcuts",
    "local terminal shell bash zsh fish powershell wsl start folder cwd",
    SMART_COMPLETION_KEYWORDS,
    TOTP_KEYWORDS,
    SUDO_KEYWORDS,
    AGENT_KEYWORDS,
    OPS_KEYWORDS,
    NOTIFY_KEYWORDS,
    AI_KEYWORDS,
    SIDEBAR_KEYWORDS,
    "connections auto-reconnect notify background command history remember restore session reopen tabs last time production paste trailing newline close tab when session ends exit logout",
    "command line cli scripting sshvault run list connect",
    "shell integration osc 133 7 prompt directory",
    "safety clipboard clear paste confirm destructive production backup retention pattern config time-machine snapshot history rollback",
    "export ssh config openssh include scp ansible git",
    "reset default settings",
  ];
  const anyMatch = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return !q || ALL_KEYWORDS.some((k) => k.includes(q));
  });

  type Msg = { ok: boolean; text: string } | null;
  // Each section keeps its own message, shown right under its own controls
  // (a shared one used to surface far from whatever action set it).
  let themeMsg = $state<Msg>(null);
  let cliMsg = $state<Msg>(null);
  let totpMsg = $state<Msg>(null);
  let sudoMsg = $state<Msg>(null);
  let exportMsg = $state<Msg>(null);
  let safetyMsg = $state<Msg>(null);

  // -- command line ------------------------------------------------------------
  const cli = $derived(vaultStore.cliStatus);
  onMount(() => void updates.loadInfo());

  // -- diagnostics: why the app closed by itself, if it did -------------------------------------------
  let crashLog = $state<import("$lib/types").CrashLogView | null>(null);
  onMount(() => void api.crash.log().then((c) => (crashLog = c)).catch(() => {}));
  const stamp = (secs: number) => new Date(secs * 1000).toLocaleString();
  async function copyCrashLog() {
    if (!crashLog?.entries.length) return;
    try {
      await writeText(crashLog.entries.map((e) => `[${stamp(e.at)}] ${e.text}`).join("\n"));
      ui.notify("info", "Copied.");
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
  }
  async function clearCrashLog() {
    try {
      await api.crash.clear();
      crashLog = crashLog ? { ...crashLog, entries: [] } : null;
    } catch (e) {
      ui.notify("error", errorMessage(e));
    }
  }
  const isWindows = navigator.userAgent.includes("Windows");
  const aliasLine = $derived(
    cli?.executable ? (isWindows ? `Set-Alias sshvault "${cli.executable}"` : `alias sshvault='${cli.executable.replace(/'/g, "'\\''")}'`) : "",
  );

  // -- hardware keys: the system's ssh-agent ---------------------------------------
  let agent = $state<SystemAgentStatus | null>(null);
  let agentBusy = $state(false);
  let agentSocket = $state("");
  let agentMsg = $state<Msg>(null);
  const agentShown = $derived(visible("connections", AGENT_KEYWORDS));
  async function loadAgent(run: () => Promise<SystemAgentStatus> = api.systemAgent.status) {
    agentBusy = true;
    agentMsg = null;
    try {
      agent = await run();
      agentSocket = agent.setting ?? "";
    } catch (e) {
      agentMsg = { ok: false, text: errorMessage(e) };
    } finally {
      agentBusy = false;
    }
  }
  // Asked only once the section is on screen: it talks to the agent.
  $effect(() => {
    if (agentShown && !agent && !agentBusy && !agentMsg) void loadAgent();
  });
  const saveAgentSocket = (path: string) => loadAgent(() => api.systemAgent.setSocket(path));

  // -- two-factor codes ----------------------------------------------------------
  const totpOn = $derived(vaultStore.totpStatus?.enabled ?? false);
  async function toggleTotp() {
    totpMsg = null;
    try {
      await vaultStore.setTotpEnabled(!totpOn);
    } catch (e) {
      totpMsg = { ok: false, text: errorMessage(e) };
    }
  }

  // -- sudo passwords ------------------------------------------------------------
  const sudoOn = $derived(vaultStore.sudoFillStatus?.enabled ?? false);
  async function toggleSudo() {
    sudoMsg = null;
    try {
      await vaultStore.setSudoFillEnabled(!sudoOn);
    } catch (e) {
      sudoMsg = { ok: false, text: errorMessage(e) };
    }
  }

  async function toggleCli() {
    try {
      await vaultStore.setCliEnabled(!cli?.enabled);
    } catch (e) {
      cliMsg = { ok: false, text: errorMessage(e) };
    }
  }

  async function importThemeFile() {
    const f = await openFile({
      multiple: false,
      directory: false,
      title: "Import a colour scheme (VS Code .json, Windows Terminal .json, iTerm2 .itermcolors)",
      filters: [{ name: "Colour schemes", extensions: ["json", "itermcolors"] }],
    });
    if (typeof f !== "string") return;
    try {
      const t = importTheme(await api.readTextFile(f), f.split(/[\\/]/).pop());
      if (!t) throw new Error("That file isn't a VS Code, Windows Terminal or iTerm2 colour scheme.");
      settings.prefs.customThemes = [...settings.prefs.customThemes.filter((x) => x.id !== t.id), t];
      settings.prefs.themeId = t.id;
      themeMsg = { ok: true, text: `Imported "${t.name}".` };
    } catch (e) {
      themeMsg = { ok: false, text: errorMessage(e) };
    }
  }

  function removeTheme(id: string) {
    settings.prefs.customThemes = settings.prefs.customThemes.filter((t) => t.id !== id);
    if (settings.prefs.themeId === id) settings.prefs.themeId = "sshvault";
  }

  // Vault-wide safety settings, edited as a draft and saved together.
  let draft = $state<VaultSettings | null>(null);
  let patternsText = $state("");
  $effect(() => {
    const s = vaultStore.settings?.settings;
    if (s && !draft) {
      draft = structuredClone($state.snapshot(s));
      patternsText = s.destructive_patterns.join("\n");
    }
  });
  let savingShared = $state(false);

  async function saveShared(e: SubmitEvent) {
    e.preventDefault();
    if (!draft) return;
    savingShared = true;
    safetyMsg = null;
    try {
      const patterns = patternsText.split("\n").map((p) => p.trim()).filter(Boolean);
      for (const p of patterns) {
        try {
          new RegExp(p.startsWith("(?i)") ? p.slice(4) : p);
        } catch {
          throw new Error(`Not a valid pattern: ${p}`);
        }
      }
      await vaultStore.saveSettings({ ...$state.snapshot(draft), destructive_patterns: patterns });
      safetyMsg = { ok: true, text: "Saved. Every device using this vault picks it up." };
    } catch (err) {
      safetyMsg = { ok: false, text: errorMessage(err) };
      draft = null; // reload what's stored
    } finally {
      savingShared = false;
    }
  }

  async function exportToFile() {
    const path = await save({ title: "Export hosts as SSH config", defaultPath: "sshvault.config" });
    if (!path) return;
    try {
      await api.exportSshConfig(path);
      exportMsg = { ok: true, text: `Exported to ${path}. Add "Include ${path}" to ~/.ssh/config.` };
    } catch (e) {
      exportMsg = { ok: false, text: errorMessage(e) };
    }
  }

  let otherClients = $state<api.InterchangeFormat[]>([]);
  void api.interchange.formats().then((f) => (otherClients = f)).catch(() => {});

  async function exportToClient(f: api.InterchangeFormat) {
    const ext = f.extensions[0];
    const path = await save({
      title: `Export hosts for ${f.name}`,
      defaultPath: `sshvault.${ext}`,
      filters: [{ name: f.name, extensions: f.extensions.filter((e) => e !== "ini") }],
    });
    if (!path) return;
    try {
      const n = await api.interchange.exportHosts(f.id, path);
      exportMsg = { ok: true, text: `Exported ${n} host${n === 1 ? "" : "s"} to ${path}. Passwords and keys are not included.` };
    } catch (e) {
      exportMsg = { ok: false, text: errorMessage(e) };
    }
  }

  async function exportToClipboard() {
    try {
      await writeText(await api.exportSshConfig(null));
      exportMsg = { ok: true, text: "SSH config copied to the clipboard." };
    } catch (e) {
      exportMsg = { ok: false, text: errorMessage(e) };
    }
  }

  async function pickShell() {
    const f = await openFile({ multiple: false, directory: false, title: "Choose a shell program" });
    if (typeof f === "string") {
      settings.prefs.localShell = f.includes(" ") ? `"${f}"` : f;
      settings.prefs.localShellId = "";
    }
  }

  void localShells.ensure();
</script>

{#snippet msgBox(m: Msg)}
  {#if m}
    <p class="mt-2 rounded-md border px-3 py-2 text-sm {m.ok ? 'border-success/30 bg-success/10 text-success' : 'border-danger/30 bg-danger/10 text-danger'}">
      {m.text}
    </p>
  {/if}
{/snippet}

<div class="flex-1 overflow-y-auto bg-base p-8">
  <div class="mx-auto flex max-w-5xl gap-8">
    <nav class="w-40 shrink-0 space-y-4">
      <h1 class="text-lg font-semibold">Settings</h1>
      <div class="relative">
        <Search size={13} class="pointer-events-none absolute left-2.5 top-1/2 -translate-y-1/2 text-fg-muted" />
        <input class="input py-1.5 pl-8 text-sm" placeholder="Search…" bind:value={searchQuery} />
      </div>
      <div class="flex flex-col gap-0.5">
        {#each CATEGORIES as c (c.id)}
          <button
            class="rounded-md px-2.5 py-1.5 text-left text-sm {!searching && activeCategory === c.id ? 'bg-accent/15 text-accent' : 'text-fg-muted hover:bg-panel-hover hover:text-fg'} {searching ? 'opacity-50' : ''}"
            disabled={searching}
            onclick={() => (activeCategory = c.id)}
          >
            {c.label}
          </button>
        {/each}
      </div>
    </nav>

    <div class="min-w-0 max-w-3xl flex-1 space-y-8 pb-8">
    {#if searching}
      <h1 class="text-lg font-semibold">Search results</h1>
      {#if !anyMatch}
        <p class="text-sm text-fg-muted">No settings match "{searchQuery.trim()}".</p>
      {/if}
    {/if}

    {#if visible("appearance", "terminal appearance theme colour color dark light font family size letter spacing padding contrast bold bright cursor block bar underline blink scrollback copy select clipboard osc 52 remote session log raw preview screen reader accessibility word separator double-click highlight words rules notify trigger command blocks margin bar images pictures sixel")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <div class="mb-1 flex items-center justify-between">
        <h2 class="flex items-center gap-2 text-sm font-semibold"><Palette size={15} class="text-accent" /> Terminal appearance</h2>
        <button class="btn-ghost py-1 text-xs" onclick={resetAppearance}><RotateCcw size={12} /> Reset</button>
      </div>
      <p class="mb-4 text-xs text-fg-muted">Saved on this computer only. Changes apply to open terminals immediately.</p>

      <label class="label" for="s-app-theme">App theme</label>
      <select id="s-app-theme" class="input mb-4 max-w-xs" bind:value={settings.prefs.appTheme}>
        <option value="dark">Dark</option>
        <option value="light">Light</option>
        <option value="system">Match system</option>
        <option value="contrast">High contrast (dark)</option>
      </select>

      <label class="label" for="s-language">{tr("settings.language")}{#if tr("settings.language") !== "Language"}<span class="ml-1">/ Language</span>{/if}</label>
      <select id="s-language" class="input max-w-xs" bind:value={settings.prefs.language}>
        <option value="auto">{tr("settings.language.auto")}</option>
        {#each LOCALES as l (l.code)}<option value={l.code}>{l.name}</option>{/each}
      </select>
      <p class="mb-4 mt-1 text-xs text-fg-muted">{tr("settings.language.note")}</p>

      <span class="label">Terminal colour theme</span>
      <div class="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
        {#each allThemes(settings.prefs.customThemes) as t (t.id)}
          <!-- The card is not itself a button: Remove is a second control, so the card is a box with the
               choosing button filling it and Remove laid over its corner. -->
          <div class="relative overflow-hidden rounded-md border text-left text-xs {settings.prefs.themeId === t.id ? 'border-accent ring-1 ring-accent' : 'border-line hover:border-fg-muted'}">
            <button type="button" class="block w-full text-left" aria-pressed={settings.prefs.themeId === t.id} onclick={() => (settings.prefs.themeId = t.id)}>
              <ThemeSwatch theme={t.theme} />
              <span class="block truncate bg-base px-2 py-1.5 {t.id.startsWith('custom-') ? 'pr-7' : ''}">{t.name}</span>
            </button>
            {#if t.id.startsWith("custom-")}
              <button type="button" class="icon-btn absolute bottom-0.5 right-0.5 h-5 w-5 text-fg-muted hover:text-danger" aria-label="Remove {t.name}" title="Remove" onclick={() => removeTheme(t.id)}>
                <X size={11} />
              </button>
            {/if}
          </div>
        {/each}
      </div>
      <div class="-mt-2 mb-4 flex flex-wrap items-center gap-3 text-xs">
        <button class="btn-secondary py-1 text-xs" onclick={importThemeFile}>Import colour scheme…</button>
        <label class="flex items-center gap-2 text-fg-muted">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.prodTint} /> Tint production terminals red
        </label>
      </div>
      {@render msgBox(themeMsg)}

      <div class="mb-4">
        <span class="label">Preview</span>
        <TerminalPreview />
      </div>

      <div class="grid grid-cols-2 gap-3">
        <div class="col-span-2">
          <label class="label" for="s-font">Font family</label>
          <input id="s-font" class="input font-mono text-xs" bind:value={settings.prefs.fontFamily} spellcheck="false" />
        </div>
        <div>
          <label class="label" for="s-size">Font size: {settings.prefs.fontSize}px</label>
          <input id="s-size" type="range" min="8" max="28" class="w-full accent-input" bind:value={settings.prefs.fontSize} />
        </div>
        <div>
          <label class="label" for="s-lh">Line height: {settings.prefs.lineHeight.toFixed(1)}</label>
          <input id="s-lh" type="range" min="1" max="2" step="0.1" class="w-full accent-input" bind:value={settings.prefs.lineHeight} />
        </div>
        <div>
          <label class="label" for="s-ls">Letter spacing: {settings.prefs.letterSpacing}px</label>
          <input id="s-ls" type="range" min="-1" max="5" step="0.5" class="w-full accent-input" bind:value={settings.prefs.letterSpacing} />
        </div>
        <div>
          <label class="label" for="s-pad">Padding: {settings.prefs.terminalPadding}px</label>
          <input id="s-pad" type="range" min="0" max="24" class="w-full accent-input" bind:value={settings.prefs.terminalPadding} />
        </div>
        <div>
          <label class="label" for="s-contrast">Minimum contrast ratio: {settings.prefs.minimumContrastRatio}</label>
          <input id="s-contrast" type="range" min="1" max="21" class="w-full accent-input" bind:value={settings.prefs.minimumContrastRatio} />
          <p class="mt-0.5 text-[11px] text-fg-muted">Brightens low-contrast text (dim colours on a dark background) for readability. 1 leaves colours as the theme sets them.</p>
        </div>
        <div>
          <label class="label" for="s-cursor-color">Cursor colour</label>
          <div class="flex items-center gap-2">
            <input id="s-cursor-color" type="color" class="h-9 w-10 shrink-0 cursor-pointer rounded-md border border-line bg-base p-0.5" value={settings.prefs.cursorColor || "#ffffff"} oninput={(e) => (settings.prefs.cursorColor = e.currentTarget.value)} />
            <button class="btn-secondary py-1 text-xs" disabled={!settings.prefs.cursorColor} onclick={() => (settings.prefs.cursorColor = "")}>Use theme's</button>
          </div>
        </div>
        <label class="flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.boldAsBright} /> Bold text uses the bright colour
        </label>
        <label class="flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.screenReaderMode} /> Screen reader mode
        </label>
        <div class="col-span-2">
          <label class="label" for="s-wordsep">Double-click word boundaries</label>
          <input id="s-wordsep" class="input font-mono text-xs" bind:value={settings.prefs.wordSeparator} placeholder="Default (space and common punctuation)" spellcheck="false" />
          <p class="mt-0.5 text-[11px] text-fg-muted">Extra characters that end a double-click selection, e.g. add <code>/</code> to stop at path separators. Empty keeps the default.</p>
        </div>
        <div>
          <label class="label" for="s-cursor">Cursor</label>
          <select id="s-cursor" class="input" bind:value={settings.prefs.cursorStyle}>
            <option value="block">Block</option>
            <option value="bar">Bar</option>
            <option value="underline">Underline</option>
          </select>
        </div>
        <div>
          <label class="label" for="s-sb">Scrollback lines</label>
          <input id="s-sb" class="input" type="number" min="100" max="100000" step="500" bind:value={settings.prefs.scrollback} />
        </div>
        <label class="flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.cursorBlink} /> Blinking cursor
        </label>
        <label class="flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.copyOnSelect} /> Copy on select
        </label>
        <label class="col-span-2 flex items-center gap-2 text-sm" title="A thin bar beside each command: green when it worked, red when it failed. Click it to copy the output or pin it. Needs shell integration.">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.commandBlocks} /> Mark each command's output in the margin (shell integration)
        </label>
        <HighlightRules />
        <label class="col-span-2 flex items-center gap-2 text-sm" title="Sixel and the iTerm2 protocol (imgcat, chafa, timg). Applies to terminals opened after the change.">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.terminalImages} /> Show pictures a program draws in the terminal
        </label>
        <label class="col-span-2 flex items-center gap-2 text-sm" title="OSC 52. tmux (with set-clipboard on), Claude Code and Neovim copy this way.">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.remoteClipboard} /> Let programs in the terminal copy to the clipboard
        </label>
        <label class="col-span-2 flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.logRaw} /> Session logs keep colours and
          control codes (raw) instead of plain text
        </label>
      </div>
    </section>
    {/if}

    {#if visible("connections", "auto-lock inactivity lock timeout minutes")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><Lock size={15} class="text-accent" /> Auto-lock</h2>
      <p class="mb-3 text-xs text-fg-muted">
        Lock the vault after a period without keyboard or mouse activity. Locking closes every terminal, SFTP session and
        forwarding rule.
      </p>
      <select class="input max-w-xs" bind:value={settings.prefs.autoLockMinutes}>
        <option value={0}>Never</option>
        {#each [5, 15, 30, 60] as m (m)}
          <option value={m}>After {m < 60 ? `${m} minutes` : "1 hour"}</option>
        {/each}
      </select>
      <p class="mt-2 text-xs text-fg-muted">Lock now, change the master password or manage backups on the <strong>Vault</strong> screen.</p>
    </section>
    {/if}

    {#if visible("updates", "update check version release install download changelog whats new")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Updates</h2>
      <p class="mb-3 text-xs text-fg-muted">
        You have version <strong class="text-fg">{updates.info?.version ?? "…"}</strong>. New versions come from the
        <button class="text-accent hover:underline" onclick={() => openUrl(RELEASES_URL)}>SSHVault releases on GitHub</button>
        and are only installed if they match the checksum GitHub publishes{updates.info?.enabled ? " or the signing key built into this app" : ""}.
        <button class="text-accent hover:underline" onclick={() => (ui.view = "changelog")}>View changelog</button>
      </p>
      <label class="flex items-center gap-2 text-sm">
        <input type="checkbox" class="accent-input" bind:checked={settings.prefs.autoUpdateCheck} />
        Check for updates when SSHVault starts
      </label>
      <div class="mt-3 flex flex-wrap items-center gap-3">
        <button class="btn-secondary py-1 text-xs" disabled={updates.checking || updates.installing} onclick={() => updates.check()}>
          {#if updates.checking}<Loader2 size={12} class="animate-spin" /> Checking…{:else}<RefreshCw size={12} /> Check for updates{/if}
        </button>
        {#if updates.available && !updates.installing}
          <button class="btn-primary py-1 text-xs" onclick={() => void installUpdate()}>
            {#if updates.canInstall}<Download size={12} /> Update to {updates.available.version}{:else}<ExternalLink size={12} /> Download {updates.available.version}{/if}
          </button>
        {/if}
        <span class="text-xs {updates.error ? 'text-danger' : 'text-fg-muted'}">
          {updates.error ?? updates.lastResult ?? (updates.lastChecked ? `Last checked ${new Date(updates.lastChecked).toLocaleString()}` : "")}
        </span>
      </div>
      {#if updates.installing}
        <div class="mt-3 max-w-sm">
          <div class="h-1.5 overflow-hidden rounded bg-base">
            <div
              class="h-full bg-accent transition-[width] {updates.progress === null ? 'w-1/3 animate-pulse' : ''}"
              style:width={updates.progress === null ? undefined : `${Math.round(updates.progress * 100)}%`}
            ></div>
          </div>
          <p class="mt-1 text-xs text-fg-muted">{updates.stage} Don't close the app.</p>
        </div>
      {:else if updates.available}
        <p class="mt-2 text-xs text-fg-muted">
          {installHint(updates.available.install)}{updates.available.size ? ` Download size ${formatSize(updates.available.size)}.` : ""}
          <button class="text-accent hover:underline" onclick={() => updates.available && openUrl(updates.available.url)}>What's new</button>
        </p>
      {/if}
    </section>
    {/if}

    {#if visible("appearance", SIDEBAR_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5">
      <div class="mb-1 flex items-center justify-between">
        <h2 class="text-sm font-semibold">Sidebar</h2>
        <button class="btn-ghost py-1 text-xs" onclick={() => { settings.prefs.railOrder = []; settings.prefs.railHidden = []; settings.prefs.railLabels = false; settings.prefs.railExpanded = false; }}>Reset</button>
      </div>
      <p class="mb-3 text-xs text-fg-muted">Choose what the icons on the left show and in what order. An entry you hide moves into the <strong>Manage</strong> menu, so it is still one click away. Hosts always stays.</p>
      <label class="mb-2 flex items-center gap-2 text-sm"><input type="checkbox" class="accent-input" bind:checked={settings.prefs.railExpanded} /> Wide sidebar, with a name beside each icon</label>
      <label class="mb-3 flex items-center gap-2 text-sm"><input type="checkbox" class="accent-input" bind:checked={settings.prefs.railLabels} disabled={settings.prefs.railExpanded} /> Show a name under each icon (narrow sidebar)</label>
      <ul class="space-y-3" aria-label="Sidebar entries">
        {#each railView.groups as g, gi (gi)}
          <li>
            <ul class="divide-y divide-line/60 rounded-md border border-line">
              {#each g as item (item.view)}
                <li class="flex items-center gap-3 px-3 py-1.5 text-sm">
                  <item.icon size={16} class="shrink-0 text-fg-muted" />
                  <span class="min-w-0 flex-1 truncate">{railName(item.view)}</span>
                  <label class="flex items-center gap-1.5 text-xs text-fg-muted"><input type="checkbox" class="accent-input" checked disabled={ALWAYS_SHOWN.includes(item.view)} aria-label="Show {railName(item.view)} in the sidebar" onchange={() => (settings.prefs.railHidden = [...settings.prefs.railHidden, item.view])} /> shown</label>
                  <button class="icon-btn h-6 w-6" aria-label="Move {railName(item.view)} up" disabled={g[0] === item} onclick={() => (settings.prefs.railOrder = moveRail(RAIL_GROUPS, settings.prefs.railOrder, item.view, -1))}><ChevronUp size={14} /></button>
                  <button class="icon-btn h-6 w-6" aria-label="Move {railName(item.view)} down" disabled={g[g.length - 1] === item} onclick={() => (settings.prefs.railOrder = moveRail(RAIL_GROUPS, settings.prefs.railOrder, item.view, 1))}><ChevronDown size={14} /></button>
                </li>
              {/each}
            </ul>
          </li>
        {/each}
        {#if railView.away.length}
          <li>
            <div class="mb-1 text-xs font-medium text-fg-muted">In the Manage menu</div>
            <ul class="divide-y divide-line/60 rounded-md border border-line">
              {#each railView.away as item (item.view)}
                <li class="flex items-center gap-3 px-3 py-1.5 text-sm">
                  <item.icon size={16} class="shrink-0 text-fg-muted" />
                  <span class="min-w-0 flex-1 truncate">{railName(item.view)}</span>
                  <label class="flex items-center gap-1.5 text-xs text-fg-muted"><input type="checkbox" class="accent-input" aria-label="Show {railName(item.view)} in the sidebar" onchange={() => (settings.prefs.railHidden = settings.prefs.railHidden.filter((v) => v !== item.view))} /> shown</label>
                </li>
              {/each}
            </ul>
          </li>
        {/if}
      </ul>
    </section>
    {/if}

    {#if visible("appearance", "layout density compact comfortable focus mode shortcuts")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Layout</h2>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="label" for="s-density">Density</label>
          <select id="s-density" class="input" bind:value={settings.prefs.density}>
            <option value="comfortable">Comfortable</option>
            <option value="compact">Compact</option>
          </select>
        </div>
        <label class="mt-5 flex items-center gap-2 text-sm">
          <input type="checkbox" class="accent-input" bind:checked={settings.prefs.focusMode} />
          Focus mode <span class="text-xs text-fg-muted">(Ctrl+Shift+U)</span>
        </label>
      </div>
      <p class="mt-2 text-xs text-fg-muted">
        Focus mode hides everything but the terminal. <button class="text-accent hover:underline" onclick={() => (ui.modal = { kind: "shortcuts" })}>Change keyboard shortcuts…</button>
      </p>
    </section>
    {/if}

    {#if visible("terminal", "local terminal shell bash zsh fish powershell wsl start folder cwd")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Local terminal</h2>
      <p class="mb-3 text-xs text-fg-muted">Which program local tabs run, and where they start. Empty uses your system's default shell in your home folder.</p>
      <div class="grid grid-cols-2 gap-3">
        <div>
          <label class="label" for="s-shell-id">Default shell</label>
          <select id="s-shell-id" class="input text-xs" bind:value={settings.prefs.localShellId} onfocus={() => void localShells.ensure()}>
            <option value="">{settings.prefs.localShell.trim() ? "Custom command" : "System default"}</option>
            {#each localShells.list as sh (sh.id)}<option value={sh.id}>{sh.label}</option>{/each}
            {#if settings.prefs.localShellId && !localShells.list.some((s) => s.id === settings.prefs.localShellId)}
              <option value={settings.prefs.localShellId}>{settings.prefs.localShellId} (not installed)</option>
            {/if}
          </select>
        </div>
        <div>
          <label class="label" for="s-cwd">Start in</label>
          <input id="s-cwd" class="input font-mono text-xs" bind:value={settings.prefs.localCwd} placeholder="~" spellcheck="false" />
        </div>
        <div class="col-span-2">
          <label class="label" for="s-shell">Custom command</label>
          <div class="flex gap-2">
            <input id="s-shell" class="input flex-1 font-mono text-xs" bind:value={settings.prefs.localShell} placeholder="used when no default shell is chosen, e.g. pwsh -NoLogo" spellcheck="false" />
            <button class="btn-secondary" onclick={pickShell}>Browse…</button>
          </div>
          <p class="mt-1 text-xs text-fg-muted">If a shell isn't found automatically (for example Git Bash or MSYS2 in an unusual folder), browse to its program. A path with spaces works as it is.</p>
          {#if localShells.noUnix}<p class="mt-1 text-xs text-warning">No Unix-like shell was found (WSL, Git Bash, MSYS2 or Cygwin), so commands such as ls, grep and awk may not work here. Install Git for Windows or WSL, or choose a shell under Settings > Local terminal.</p>{/if}
        </div>
      </div>
    </section>
    {/if}

    {#if visible("connections", "connections auto-reconnect notify background command history remember restore session reopen tabs last time production paste trailing newline tray system tray minimize close window keep running exit quit close tab when session ends logout")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Connections</h2>
      <label class="flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.closeToTray} disabled={trayAvailable === false} />
        <span>
          Keep running in the tray when the window is closed
          <span class="block text-xs text-fg-muted">
            {#if trayAvailable === false}
              Not available: this desktop has no tray to bring the window back (on Linux it needs an AppIndicator library, such as libayatana-appindicator3). Closing the window quits.
            {:else}
              Sessions, tunnels, the SSH agent and schedules keep going. The tray icon opens the window again; its Exit quits. Off: closing the window quits, as before.
            {/if}
          </span>
        </span>
      </label>
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.autoReconnect} />
        <span>
          Reconnect automatically when a connection drops
          <span class="block text-xs text-fg-muted">Up to three attempts, a few seconds apart. Typing <code>exit</code> or closing the tab never reconnects.</span>
        </span>
      </label>
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.closeTabOnSessionEnd} />
        <span>
          Close tab when session ends
          <span class="block text-xs text-fg-muted">When you type <code>exit</code> or the server ends the session, the tab closes by itself. Off: it stays open with a "session closed" notice, so you can read the output and reconnect. A connection that drops always stays open.</span>
        </span>
      </label>
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.restoreLastSession} />
        <span>
          Reopen the tabs that were open last time, after unlocking
          <span class="block text-xs text-fg-muted">Only when nothing's open yet. The targets are remembered on this computer, never in the vault; saved passwords and keys apply as usual.</span>
        </span>
      </label>
      {#if settings.prefs.restoreLastSession}
        <label class="ml-6 mt-2 flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.restoreSkipProduction} />
          <span>
            Leave production hosts closed; reconnect them by hand
          </span>
        </label>
      {/if}
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.notifyBackground} />
        <span>
          Notify me when a long command finishes in a background tab
          <span class="block text-xs text-fg-muted">Needs shell integration (below) to know when commands end; the terminal bell always notifies.</span>
        </span>
      </label>
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.rememberCommands} />
        <span>
          Remember the commands I run on each host
          <span class="block text-xs text-fg-muted">
            Off by default. Kept as plain text on this computer only, never in the vault, and offered in the command palette. Commands can contain passwords and tokens; turning this off deletes the saved history.
          </span>
        </span>
      </label>
      <button class="btn-ghost mt-2 border border-line py-1 text-xs" onclick={() => { settings.clearHistory(); ui.notify("info", "Command history cleared."); }}>Clear command history</button>
      <label class="mt-3 flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.trimPasteNewline} />
        <span>
          Drop one trailing newline from a paste
          <span class="block text-xs text-fg-muted">Copying a line from a file or editor often adds a trailing newline; without this, pasting it submits an extra blank line.</span>
        </span>
      </label>
    </section>
    {/if}

    {#if visible("connections", TOTP_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><ShieldCheck size={15} class="text-accent" /> Two-factor codes</h2>
          <p class="text-xs text-fg-muted">
            Answer a server's "Verification code" question for you, from a secret saved on a credential. Off by default: nothing is
            sent until you turn this on and add a secret to a credential, and you can keep typing codes by hand on any host.
          </p>
        </div>
        <button class="btn-{totpOn ? 'ghost border border-line' : 'primary'} shrink-0" onclick={toggleTotp}>{totpOn ? "Turn off" : "Turn on"}</button>
      </div>
      {@render msgBox(totpMsg)}
      {#if totpOn}
        <p class="mt-3 text-xs text-fg-muted">
          Open a credential under <strong>Credentials</strong> and paste the secret (or the <code>otpauth://</code> link) your authenticator
          app gave you. A code is sent only to a question that asks for one, never to a password question.
        </p>
        <p class="mt-2 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-fg-muted">
          With the secret saved here, anyone who opens this vault can log in without your phone. The vault is encrypted and the
          secret is stored like the password beside it, but a second factor kept next to the first no longer protects against
          someone who gets into the vault. This setting applies to this computer only.
        </p>
        <p class="mt-2 text-xs text-fg-muted">
          Opening a second connection to the same host in the same 30 seconds waits for the next code, because servers refuse a code they
          have already accepted.
        </p>
      {/if}
    </section>
    {/if}

    {#if visible("connections", SUDO_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5" data-testid="settings-sudo">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><LockKeyhole size={15} class="text-accent" /> Sudo passwords</h2>
          <p class="text-xs text-fg-muted">
            Offer to fill a saved password when <code>sudo</code> asks for one in a terminal. Off by default. When it is on, you still
            choose which hosts use it, and nothing is sent until you accept.
          </p>
        </div>
        <button class="btn-{sudoOn ? 'ghost border border-line' : 'primary'} shrink-0" aria-label={sudoOn ? "Turn off sudo passwords" : "Turn on sudo passwords"} onclick={toggleSudo}>{sudoOn ? "Turn off" : "Turn on"}</button>
      </div>
      {@render msgBox(sudoMsg)}
      {#if sudoOn}
        <p class="mt-3 text-xs text-fg-muted">
          Edit a host and choose a password under <strong>Connection → Sudo password</strong>, then connect again. This setting applies to
          this computer only. Turning it off works at once and keeps the saved passwords.
        </p>
        <p class="mt-2 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-fg-muted">
          Before sending, SSHVault asks the server whether sudo is really waiting. A server or account that someone else got into can lie
          about that and get the password, so accept only when you have just run sudo yourself.
        </p>
      {/if}
    </section>
    {/if}

    {#if agentShown}
    <section class="rounded-xl border border-line bg-panel p-5" data-testid="system-agent">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><KeyRound size={15} class="text-accent" /> Hardware keys and the system SSH agent</h2>
          <p class="text-xs text-fg-muted">
            A key that lives on a device (a YubiKey or another FIDO2 security key, a smart card, a PKCS#11 token) can't be copied into the
            vault. SSHVault uses it through the ssh-agent already running on this computer: add the key to that agent
            (<code>ssh-add</code>), then choose <strong>ssh-agent</strong> as the host's or credential's login. When the key needs a touch,
            the terminal says so.
          </p>
        </div>
        <button class="btn-ghost shrink-0 border border-line" onclick={() => loadAgent()} disabled={agentBusy}>
          {#if agentBusy}<Loader2 size={14} class="animate-spin" />{:else}<RefreshCw size={14} />{/if} Check
        </button>
      </div>
      {@render msgBox(agentMsg)}
      {#if agent}
        {#if agent.source}
          <p class="mt-3 text-xs text-fg-muted">Agent in use: <code class="break-all">{agent.source}</code></p>
        {/if}
        {#if agent.error}
          <p class="mt-2 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-fg-muted" data-testid="system-agent-error">{agent.error}</p>
        {:else if agent.keys.length === 0}
          <p class="mt-2 rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-xs text-fg-muted">
            This agent holds no keys. Add one with <code>ssh-add</code>, or point SSHVault at the agent that has your key below.
          </p>
        {:else}
          <ul class="mt-2 divide-y divide-line rounded-md border border-line text-xs" data-testid="system-agent-keys">
            {#each agent.keys as k (k.fingerprint + k.algorithm)}
              <li class="flex flex-wrap items-center gap-x-2 gap-y-1 px-3 py-2">
                <span class="font-medium">{k.comment || "(no name)"}</span>
                {#if k.security_key}<Badge tone="accent">security key · touch</Badge>{/if}
                {#if k.certificate}<Badge>certificate</Badge>{/if}
                {#if !k.usable}<Badge tone="warning">not supported</Badge>{/if}
                <span class="text-fg-muted">{k.algorithm}</span>
                <code class="basis-full break-all text-fg-muted">{k.fingerprint}</code>
              </li>
            {/each}
          </ul>
        {/if}
        <label class="mt-4 block text-xs font-medium" for="agent-socket">Agent socket on this computer</label>
        <div class="mt-1 flex gap-2">
          <input id="agent-socket" class="input flex-1 font-mono text-xs" bind:value={agentSocket} placeholder="Found automatically" spellcheck="false" autocomplete="off" />
          <button class="btn-primary shrink-0" onclick={() => saveAgentSocket(agentSocket)} disabled={agentBusy || agentSocket.trim() === (agent.setting ?? "")}>Use</button>
          {#if agent.setting}
            <button class="btn-ghost shrink-0 border border-line" onclick={() => saveAgentSocket("")} disabled={agentBusy}>Find automatically</button>
          {/if}
        </div>
        <p class="mt-1 text-xs text-fg-muted">
          Leave empty to use <code>SSH_AUTH_SOCK</code>, then <code>IdentityAgent</code> from <code>~/.ssh/config</code>, then the usual
          sockets of ssh-agent, GNOME Keyring, yubikey-agent, 1Password, Secretive, Bitwarden and gpg-agent (on Windows: OpenSSH's agent,
          then Pageant). Set it when your key's agent is a different one, for example
          <code>~/.gnupg/S.gpg-agent.ssh</code>. An app opened from the desktop menu often doesn't see the
          <code>SSH_AUTH_SOCK</code> your terminal has. Agent forwarding uses the same agent.
        </p>
        {#if !agent.setting && agent.places.length > 1}
          <div class="mt-2 flex flex-wrap items-center gap-1.5 text-xs text-fg-muted">
            Found:
            {#each agent.places as p (p.path)}
              <button class="rounded border border-line px-1.5 py-0.5 hover:bg-panel-hover" title={p.path} onclick={() => saveAgentSocket(p.path)}>{p.from}</button>
            {/each}
          </div>
        {/if}
      {/if}
    </section>
    {/if}

    {#if visible("integrations", "command line cli scripting sshvault run list connect")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <div class="flex items-start justify-between gap-3">
        <div>
          <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><SquareTerminal size={15} class="text-accent" /> Command line</h2>
          <p class="text-xs text-fg-muted">
            Use your hosts from scripts and your own terminal while the vault is unlocked. Off by default; only programs
            running as you on this computer can connect, and <code>run</code> asks you here before touching any server.
          </p>
        </div>
        <button class="btn-{cli?.enabled ? 'ghost border border-line' : 'primary'} shrink-0" onclick={toggleCli}>{cli?.enabled ? "Turn off" : "Turn on"}</button>
      </div>
      {@render msgBox(cliMsg)}
      {#if cli?.enabled}
        <pre class="mt-3 overflow-x-auto rounded-md border border-line bg-base p-2 font-mono text-[11px] leading-snug">sshvault status
sshvault list --group Production
sshvault connect web-01
sshvault run --tag frontend -- uptime
sshvault run web-01 db-01 --json -- df -h /</pre>
        {#if aliasLine}
          <p class="mt-2 text-xs text-fg-muted">If <code>sshvault</code> isn't on your PATH, add this to your shell profile:</p>
          <div class="mt-1 flex items-center gap-2">
            <code class="min-w-0 flex-1 truncate rounded-md border border-line bg-base px-2 py-1.5 font-mono text-xs" title={aliasLine}>{aliasLine}</code>
            <button class="btn-secondary py-1 text-xs" onclick={() => { void writeText(aliasLine); ui.notify("info", "Copied."); }}><Copy size={12} /> Copy</button>
          </div>
        {/if}
      {/if}
    </section>
    {/if}

    {#if visible("terminal", SMART_COMPLETION_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Smart completion</h2>
      <p class="mb-3 text-xs text-fg-muted">
        Suggests the rest of a command while you type at a shell prompt. Nothing is typed for you: a suggestion is only shown, and you accept it
        with a key. It stays out of full-screen programs like vim and tmux, and out of password prompts.
      </p>
      <label class="flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.smartCompletion} />
        <span>
          Smart completion
          <span class="block text-xs text-fg-muted">The master switch: off turns every part below off, in every tab, at once. Each host can override it in its own settings.</span>
        </span>
      </label>
      <div class="ml-6 mt-3 space-y-2 {settings.prefs.smartCompletion ? '' : 'opacity-50'}">
        <label class="flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion} bind:checked={settings.prefs.acInline} />
          <span>
            Suggest as I type
            <span class="block text-xs text-fg-muted">A faint suggestion after the cursor, from commands typed before. → or End accepts it.</span>
          </span>
        </label>
        <label class="flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion} bind:checked={settings.prefs.acMenu} />
          <span>
            Show a list of matches
            <span class="block text-xs text-fg-muted">Ctrl+Space opens it. Tab stays the shell's own; you can give it to the list under Keyboard shortcuts.</span>
          </span>
        </label>
        <label class="ml-6 flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion || !settings.prefs.acMenu} bind:checked={settings.prefs.acSnippets} />
          <span>Include my snippets</span>
        </label>
        <label class="ml-6 flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion || !settings.prefs.acMenu} bind:checked={settings.prefs.acOptions} />
          <span>
            Include command options and subcommands (git, docker, systemctl, …)
            <span class="block text-xs text-fg-muted" data-testid="spec-source">{specSource.commands} commands, from {specSource.package} {specSource.version} (MIT){specSource.handwritten?.length ? `, plus ${specSource.handwritten.length} written for this app` : ""}.</span>
          </span>
        </label>
        <label class="ml-6 flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion || !settings.prefs.acMenu} bind:checked={settings.prefs.acRemotePaths} />
          <span>
            Look up file and folder names on the host
            <span class="block text-xs text-fg-muted">Opens an extra SSH channel to the host you are already connected to. Nothing else leaves this computer.</span>
          </span>
        </label>
        <label class="ml-12 flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.smartCompletion || !settings.prefs.acMenu || !settings.prefs.acRemotePaths} bind:checked={settings.prefs.acSeedHistory} />
          <span>
            Learn from the host's own shell history
            <span class="block text-xs text-fg-muted">Once per host, reads the last few hundred commands from its <code>.bash_history</code>, <code>.zsh_history</code> or fish history, so a new computer is not empty. Commands that look like they hold a password or token are skipped. Off until you turn it on; never on production hosts.</span>
          </span>
        </label>
      </div>
      <p class="mt-3 text-xs text-fg-muted">
        Suggestions come from the commands you have typed in this session. They are kept for next time only if
        <strong>Remember the commands I run on each host</strong> (above) is on. Commands that look like they contain a password or token, and
        commands you start with a space, are never suggested. Production hosts use history only unless the host says otherwise.
      </p>
    </section>
    {/if}

    {#if visible("integrations", OPS_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Alerts and monitoring history</h2>
      <p class="mb-3 text-xs text-fg-muted">
        Alerts watch the hosts you turned monitoring on for (Fleet), and only while this app is open. They show a notice, an operating-system
        notification when the window is behind others, and a list under Operations. Nothing leaves this computer.
      </p>
      <label class="flex items-start gap-2 text-sm">
        <input type="checkbox" class="mt-0.5 accent-input" bind:checked={settings.prefs.alerts} />
        <span>Tell me when a monitored host has a problem<span class="block text-xs text-fg-muted">Off until you switch it on.</span></span>
      </label>
      <div class="ml-6 mt-3 space-y-3 {settings.prefs.alerts ? '' : 'opacity-50'}">
        <label class="flex items-center gap-2 text-sm"><input type="checkbox" class="accent-input" disabled={!settings.prefs.alerts} bind:checked={settings.prefs.alertDown} /> A host stops answering (two checks in a row, a minute apart)</label>
        <div class="grid grid-cols-3 gap-3">
          {#each [["alertCpu", "CPU over"], ["alertMem", "Memory over"], ["alertDisk", "Disk over"]] as [key, label] (key)}
            <div>
              <label class="label" for="al-{key}">{label} (%)</label>
              <input id="al-{key}" class="input" type="number" min="0" max="100" disabled={!settings.prefs.alerts} bind:value={settings.prefs[key as "alertCpu" | "alertMem" | "alertDisk"]} />
            </div>
          {/each}
        </div>
        <label class="flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.alerts} bind:checked={settings.prefs.alertServices} />
          <span>A systemd service fails <span class="block text-xs text-fg-muted">Checked with the other readings, only on hosts that run systemd. Each failed service is announced once; the services page lists and restarts them.</span></span>
        </label>
        <p class="-mt-1 text-xs text-fg-muted">0 turns a limit off. A reading must stay over it for</p>
        <div class="flex items-center gap-2 text-sm">
          <input class="input w-20" type="number" min="1" max="20" disabled={!settings.prefs.alerts} bind:value={settings.prefs.alertSamples} aria-label="Readings in a row" />
          <span class="text-xs text-fg-muted">readings in a row (30 seconds apart) before it counts.</span>
        </div>
        <div class="flex flex-wrap items-center gap-2 text-sm">
          <label class="flex items-center gap-2"><input type="checkbox" class="accent-input" disabled={!settings.prefs.alerts} bind:checked={settings.prefs.alertQuiet} /> Quiet hours, from</label>
          <input class="input w-28" type="time" disabled={!settings.prefs.alerts || !settings.prefs.alertQuiet} bind:value={settings.prefs.alertQuietFrom} aria-label="Quiet from" />
          <span>to</span>
          <input class="input w-28" type="time" disabled={!settings.prefs.alerts || !settings.prefs.alertQuiet} bind:value={settings.prefs.alertQuietTo} aria-label="Quiet until" />
          <span class="text-xs text-fg-muted">Alerts still reach the list, but nothing pops up.</span>
        </div>
        <div class="flex flex-wrap items-center gap-2 text-sm">
          <label for="al-from">Announce</label>
          <select id="al-from" class="input w-52" disabled={!settings.prefs.alerts} bind:value={settings.prefs.alertNotifyFrom}>
            <option value="info">everything, recoveries too</option>
            <option value="warning">warnings and critical alerts</option>
            <option value="critical">critical alerts only</option>
          </select>
          <span class="text-xs text-fg-muted">The list always has all of them.</span>
        </div>
        <label class="flex items-start gap-2 text-sm">
          <input type="checkbox" class="mt-0.5 accent-input" disabled={!settings.prefs.alerts} bind:checked={settings.prefs.alertKeepHistory} />
          <span>Keep the alert list on this computer between runs <span class="block text-xs text-fg-muted">Host names and messages, saved with your other settings here, never in the vault. Off by default; switching it off deletes the saved list.</span></span>
        </label>
      </div>

      <div class="mt-5 border-t border-line pt-4">
        <label class="label" for="keep">Keep the monitoring charts for</label>
        <select id="keep" class="input w-64" bind:value={settings.prefs.metricsKeep}>
          <option value="off">15 minutes (in memory only)</option>
          <option value="day">A day, on this computer</option>
          <option value="week">A week, on this computer</option>
        </select>
        <p class="mt-1 text-xs text-fg-muted">
          Kept as one-minute averages of CPU, memory and network, in this app's storage on this computer; never synced and not encrypted.
          Choosing 15 minutes deletes what was kept.
        </p>
      </div>
    </section>
    {/if}

    {#if visible("terminal", "shell integration osc 133 7 prompt directory")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><TerminalSquare size={15} class="text-accent" /> Shell integration</h2>
      <p class="mb-3 text-xs text-fg-muted">
        Add this to the shell startup file <em>on the servers you connect to</em>. SSHVault then shows the current
        directory in the pane header (with "browse in SFTP" and "new tab here"), records command history (if enabled above) with exit
        codes, jumps between prompts (Ctrl+Shift+↑/↓), copies the last command's output, and can notify you when a
        long command finishes. It's the same OSC 133 / OSC 7 convention VS Code, WezTerm and Kitty use.
      </p>
      <div class="space-y-3">
        {#each SHELL_SNIPPETS as s (s.shell)}
          <div>
            <div class="mb-1 flex items-center justify-between text-xs">
              <span><strong>{s.shell}</strong> <span class="text-fg-muted">· {s.file}</span></span>
              <button class="btn-ghost py-0.5 text-xs" onclick={() => { void writeText(s.text); ui.notify("info", `${s.shell} snippet copied.`); }}><Copy size={12} /> Copy</button>
            </div>
            <pre class="overflow-x-auto rounded-md border border-line bg-base p-2 font-mono text-[11px] leading-snug">{s.text}</pre>
          </div>
        {/each}
      </div>
    </section>
    {/if}

    {#if visible("safety", "safety clipboard clear paste confirm destructive production backup retention pattern config time-machine snapshot history rollback")}
    {#if draft}
      <form class="rounded-xl border border-line bg-panel p-5" onsubmit={saveShared}>
        <div class="mb-1 flex items-center gap-2">
          <h2 class="flex items-center gap-2 text-sm font-semibold"><ShieldAlert size={15} class="text-accent" /> Safety</h2>
          <Badge tone="accent">Synced</Badge>
        </div>
        <p class="mb-4 text-xs text-fg-muted">
          Stored in the vault and shared by every device that opens it. Unlike the rest of this page, changes here need
          <strong>Save</strong>, so a slip of the keyboard never lowers a safety check on every computer that opens this
          vault.
        </p>
        <div class="grid grid-cols-2 gap-3">
          <div>
            <label class="label" for="s-clip">Clear copied secrets after</label>
            <select id="s-clip" class="input" bind:value={draft.clipboard_clear_secs}>
              {#each [10, 20, 30, 45, 60, 120] as n (n)}<option value={n}>{n} seconds</option>{/each}
            </select>
          </div>
          <div>
            <label class="label" for="s-paste">Confirm pastes of</label>
            <select id="s-paste" class="input" bind:value={draft.paste_confirm_lines}>
              <option value={0}>Never ask</option>
              {#each [2, 3, 5, 10] as n (n)}<option value={n}>{n} or more lines</option>{/each}
            </select>
          </div>
          <div>
            <label class="label" for="s-ret">Keep backups</label>
            <input id="s-ret" class="input" type="number" min="1" max="1000" bind:value={draft.backup_retention} />
          </div>
          <label class="col-span-2 flex cursor-pointer items-start gap-3 text-sm">
            <input type="checkbox" class="mt-1 shrink-0 accent-input" bind:checked={draft.forwarded_agent_approval} />
            <span>
              <span class="font-medium">Ask before a host with your agent forwarded signs</span>
              <span class="block text-xs text-fg-muted">
                Every signature a forwarded host asks for is announced in a notice either way. With this on, each one also waits for your
                yes, so a host you only half trust cannot use your keys behind your back.
              </span>
            </span>
          </label>
          <div class="col-span-2">
            <label class="label" for="s-pat">Ask before running these on production hosts <span class="font-normal text-fg-muted">(one regular expression per line)</span></label>
            <textarea id="s-pat" class="input font-mono text-xs" rows="6" bind:value={patternsText} spellcheck="false"></textarea>
            <p class="mt-1 text-xs text-fg-muted">
              A safety net, not a guarantee: typed commands are matched as best the app can see them, so aliases, scripts and
              shell history can bypass it.
            </p>
          </div>
        </div>
        <button class="btn-primary mt-4" type="submit" disabled={savingShared}>{savingShared ? "Saving…" : "Save"}</button>
        {@render msgBox(safetyMsg)}
      </form>
    {/if}
    <div class="mt-4"><SafetySettingsSection /></div>
    {/if}

    {#if visible("integrations", "export ssh config openssh include scp ansible git")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Use your hosts from the command line</h2>
      <p class="mb-3 text-xs text-fg-muted">
        Export every host as an OpenSSH config, then add <code>Include /path/to/file</code> to <code>~/.ssh/config</code>
        so <code>ssh</code>, <code>scp</code>, Ansible and git use the same names. Keys stay in the vault; the file only has
        names, addresses, users, ports and jump hosts.
      </p>
      <div class="flex gap-2">
        <button class="btn-secondary" onclick={exportToFile}>Save to file…</button>
        <button class="btn-secondary" onclick={exportToClipboard}>Copy to clipboard</button>
      </div>
      {#if otherClients.length}
        <p class="mb-2 mt-4 text-xs text-fg-muted">
          Or move to another client. Only names, addresses, ports, users, key file paths and folders are written; passwords
          and keys stay in the vault.
        </p>
        <div class="flex flex-wrap gap-2">
          {#each otherClients as f (f.id)}
            <button class="btn-secondary" onclick={() => exportToClient(f)}>Export for {f.name}…</button>
          {/each}
        </div>
      {/if}
      {@render msgBox(exportMsg)}
    </section>
    {/if}

    {#if visible("integrations", AI_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5" data-testid="ai-settings">
      <h2 class="mb-1 text-sm font-semibold">AI assistant (experimental)</h2>
      <p class="mb-3 text-xs text-fg-muted">Lets a provider you choose comment on your Insights checks. You see each request before it is sent. It never holds host names, addresses, passwords, keys, logs or files, and the model cannot run anything.</p>
      <AiSettings />
    </section>
    {/if}

    {#if visible("integrations", NOTIFY_KEYWORDS)}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Notification channels</h2>
      <p class="mb-3 text-xs text-fg-muted">Where the Monitoring page sends its alerts: Telegram, Bale or email.</p>
      <NotifyChannelsSettings />
    </section>
    {/if}

    {#if visible("advanced", "diagnostics crash log closed unexpectedly problem bug report")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 text-sm font-semibold">Diagnostics</h2>
      <p class="mb-3 text-xs text-fg-muted">
        If SSHVault ever closes by itself, the reason is written to a small file on this computer: when, and the place in the
        program that stopped. It never holds passwords or the contents of your vault, and it is never sent anywhere. Attach it
        to a bug report if you make one.
      </p>
      {#if crashLog?.entries.length}
        <ul class="mb-3 max-h-48 space-y-2 overflow-auto rounded-md border border-line bg-base p-3 font-mono text-[11px]">
          {#each crashLog.entries as e (e.at + e.text)}<li><span class="text-fg-muted">{stamp(e.at)}</span> {e.text}</li>{/each}
        </ul>
        <div class="flex flex-wrap items-center gap-2">
          <button class="btn-secondary py-1 text-xs" onclick={() => void copyCrashLog()}>Copy</button>
          <button class="btn-ghost py-1 text-xs" onclick={() => void clearCrashLog()}>Clear</button>
          <span class="truncate font-mono text-[11px] text-fg-muted" title={crashLog.path}>{crashLog.path}</span>
        </div>
      {:else}
        <p class="text-xs text-fg-muted">Nothing recorded: it has not closed unexpectedly.</p>
      {/if}
    </section>
    {/if}

    {#if visible("advanced", "reset default settings")}
    <section class="rounded-xl border border-line bg-panel p-5">
      <h2 class="mb-1 flex items-center gap-2 text-sm font-semibold"><RotateCcw size={15} class="text-accent" /> Reset</h2>
      <p class="mb-4 text-xs text-fg-muted">
        Puts every per-computer setting back to its default: appearance, layout, shortcuts, imported themes, auto-lock,
        local shell and update checks. Vault settings and your hosts are not touched.
      </p>
      <button class="btn-ghost border border-danger/40 text-danger hover:bg-danger/10" onclick={resetAll}>Reset all settings…</button>
    </section>
    {/if}
    </div>
  </div>
</div>
