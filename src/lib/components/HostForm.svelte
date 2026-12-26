<script lang="ts">
  import * as api from "$lib/api";
  import { allThemes } from "$lib/themes";
  import { normalizeMac, validBroadcast } from "$lib/wol";
  import { INTER_KNOCK_DEFAULT, INTER_KNOCK_MAX, INTER_KNOCK_MIN, POST_KNOCK_DEFAULT, POST_KNOCK_MAX, formatSequence, knockProblems, parseSequence } from "$lib/portknock";
  import { MAX_TIMEOUT as EXPECT_MAX_TIMEOUT, problem as expectProblem } from "$lib/expect";
  import { PRESETS as COMMAND_PRESETS, renderCommand } from "$lib/commandhost";
  import { settings } from "$lib/stores/settings.svelte";
  import { FONT_MAX, FONT_MIN, SCROLLBACK_MAX, SCROLLBACK_MIN, cleanProfile } from "$lib/terminalprofile";
  import { RDP_SIZES, formatFingerprint } from "$lib/rdp";
  import Combobox from "./Combobox.svelte";
  import { groupOptions, hostOptions } from "$lib/pickeroptions";
  import { Bot, Check, Copy, Eye, EyeOff, FileKey, HelpCircle, KeyRound, Loader2, Lock, Sparkles, Users, Wifi, X } from "lucide-svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import Modal, { DISCARD } from "./Modal.svelte";
  import { revealIdentity } from "$lib/secrets.svelte";
  import { ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import { hostMode } from "$lib/completion/policy";
  import { ENVIRONMENTS, emptyFtp, emptyHost, emptyRdp, emptyVnc, errorMessage, type FtpTls, type Host, type HostCredentials, type InlineAuth, type SudoCredentials, type Uuid } from "$lib/types";

  let { id, group }: { id: Uuid | null; group?: string } = $props();

  // The form is remounted via {#key} when the id changes, so capturing the initial value is intended.
  // svelte-ignore state_referenced_locally
  const existing = id ? vaultStore.hostById.get(id)?.data : undefined;
  // The revision being edited: a change from another device meanwhile is merged or reported, never overwritten.
  // svelte-ignore state_referenced_locally
  const baseRev = id ? (vaultStore.hostById.get(id)?.rev ?? null) : null;
  // svelte-ignore state_referenced_locally
  let form = $state<Host>(existing ? structuredClone($state.snapshot(existing)) : { ...emptyHost(), group: group ?? "" });
  let tags = $state(form.tags.join(", "));
  const knownEnv = (v: string | undefined) => ENVIRONMENTS.some((e) => e.value === (v ?? ""));
  let envChoice = $state(knownEnv(form.environment) ? (form.environment ?? "") : "custom");
  let customEnv = $state(knownEnv(form.environment) ? "" : (form.environment ?? ""));
  let customFields = $state(
    Object.entries(form.custom ?? {})
      .map(([k, v]) => `${k}=${v}`)
      .join("\n"),
  );
  let error = $state<string | null>(null);
  let busy = $state(false);

  // -- credentials ---------------------------------------------------------

  type Mode = "password" | "key" | "keychain" | "ask";
  type KeySource = "keep" | "manager" | "generate" | "file" | "paste" | "agent";

  // The identity this host uses now, as listed (secrets redacted).
  const current = existing?.identity_id ? vaultStore.identityById.get(existing.identity_id)?.data : undefined;
  // svelte-ignore state_referenced_locally
  const owned = !!current && !!id && current.for_host === id;

  let mode = $state<Mode>(
    !existing ? "password" : !current ? "ask" : !owned ? "keychain" : current.auth.type === "password" ? "password" : "key",
  );
  let username = $state(owned ? current!.username : "");
  let password = $state("");
  let showPassword = $state(false);
  let keySource = $state<KeySource>(
    owned && current!.auth.type === "private_key"
      ? "keep"
      : owned && current!.auth.type === "agent"
        ? "agent"
        : owned && current!.auth.type === "key"
          ? "manager"
          : vaultStore.keys.some((k) => k.data?.private_key !== undefined)
            ? "manager"
            : "generate",
  );
  let managerKeyId = $state<Uuid | "">(owned && current!.auth.type === "key" ? current!.auth.key_id : "");
  const managerKeys = $derived(vaultStore.keys.filter((k) => k.data && k.data.private_key !== undefined));
  let keyText = $state("");
  let keyFile = $state<string | null>(null);
  let passphrase = $state("");
  let identityId = $state<Uuid | "">(!owned && existing?.identity_id ? existing.identity_id : "");
  let saveToKeychain = $state(false);
  let keychainLabel = $state("");

  const hasSavedPassword = owned && current?.auth.type === "password";
  const hasSavedKey = owned && current?.auth.type === "private_key";

  // Keychain choices: shared identities, plus this host's own if it has one.
  const keychainChoices = $derived(vaultStore.identities.filter((i) => !i.data?.for_host || i.data.for_host === id));

  // -- sudo password -------------------------------------------------------

  type SudoChoice = "login" | "password" | "identity";
  const savedSudoRef = existing?.sudo?.identity_id;
  // A password of the host's own, not a Keychain credential. A duplicated host shares the original's.
  const savedSudo = savedSudoRef && savedSudoRef !== existing?.identity_id ? vaultStore.identityById.get(savedSudoRef)?.data : undefined;
  const hasSavedSudo = !!savedSudo?.for_host;
  let sudoOn = $state(existing?.sudo?.mode === "ask");
  let sudoChoice = $state<SudoChoice>(!savedSudoRef ? "login" : hasSavedSudo ? "password" : "identity");
  let sudoIdentityId = $state<Uuid | "">(savedSudoRef && !hasSavedSudo ? savedSudoRef : "");
  // Only what is typed here; the stored password is never loaded into the form.
  let sudoPassword = $state("");
  let showSudoPassword = $state(false);

  // Hidden while sudo passwords are off in Settings, except on a host that has one: it must stay possible to remove it.
  const sudoEnabled = $derived(vaultStore.sudoFillStatus?.enabled ?? false);
  const isSsh = $derived(!form.protocol || form.protocol === "ssh");
  /** The login as the form stands, after the group's default; null when it is only asked for at connect. */
  const sudoLogin = $derived.by(() => {
    if (mode === "password" || mode === "key") return { user: username.trim(), password: mode === "password" };
    const ref = mode === "keychain" ? identityId : (vaultStore.groupDefault(form, "default_identity_id") as Uuid | undefined);
    const ident = ref ? vaultStore.identityById.get(ref)?.data : undefined;
    return ident ? { user: ident.username, password: ident.auth.type === "password" } : null;
  });
  // A separate password is stored under the login's user name, so there has to be one.
  const sudoOwnAllowed = $derived(!!sudoLogin || hasSavedSudo);
  const sudoChoiceValid = $derived(sudoChoice === "login" ? !!sudoLogin?.password : sudoChoice === "password" ? sudoOwnAllowed : true);
  const sudoChoices = $derived(vaultStore.identities.filter((i) => i.data && !i.data.for_host && i.data.auth.type === "password"));
  const sudoOtherUser = $derived.by(() => {
    const user = sudoChoice === "identity" && sudoIdentityId ? vaultStore.identityById.get(sudoIdentityId)?.data?.username : undefined;
    return user !== undefined && sudoLogin && user !== sudoLogin.user ? sudoLogin.user : null;
  });

  /** The saved password is another account's once the login's user name changes, so it has to be typed again. */
  const sudoOldUser = $derived(hasSavedSudo && sudoLogin?.user && sudoLogin.user !== savedSudo!.username ? savedSudo!.username : null);

  function setSudo(on: boolean) {
    sudoOn = on;
    if (on && !sudoChoiceValid) sudoChoice = sudoLogin?.password ? "login" : sudoOwnAllowed ? "password" : "identity";
  }

  /** What the section says now; parts that don't matter are left out, so switching on and off again is no change. */
  const sudoState = () =>
    JSON.stringify(sudoOn ? [sudoChoice, sudoChoice === "identity" ? sudoIdentityId : "", sudoChoice === "password" ? sudoPassword : ""] : null);
  const initialSudo = sudoState();

  function sudoCredentials(): SudoCredentials {
    // Hidden for other protocols, Mosh and while off in Settings: whatever is saved stays, unused.
    if (!isSsh || form.mosh || (!sudoEnabled && !existing?.sudo)) return { mode: "keep" };
    if (sudoOn && !sudoChoiceValid) throw new Error("Choose which password to fill for sudo, or switch it off");
    if (sudoOn && sudoChoice === "password" && !sudoPassword && sudoOldUser !== null) throw new Error(`The saved sudo password is for ${sudoOldUser}. Enter the one for ${sudoLogin!.user}`);
    if (sudoState() === initialSudo) return { mode: "keep" };
    if (!sudoOn) return { mode: "off" };
    if (sudoChoice === "login") return { mode: "login" };
    if (sudoChoice === "identity") {
      if (!sudoIdentityId) throw new Error("Choose a Keychain password for sudo");
      return { mode: "identity", identity_id: sudoIdentityId };
    }
    if (!sudoPassword && !hasSavedSudo) throw new Error("Enter the sudo password");
    return { mode: "password", password: sudoPassword || null };
  }

  // Everything the user can edit, as one string: closing with changes asks first.
  const fingerprint = () =>
    JSON.stringify([
      $state.snapshot(form), tags, envChoice, customEnv, customFields, mode, username, password, keySource, managerKeyId,
      keyText, keyFile, passphrase, identityId, saveToKeychain, keychainLabel, sudoState(),
    ]);
  const initial = fingerprint();
  const dirty = $derived(fingerprint() !== initial);

  let generatedKey = $state<string | null>(null);
  let copied = $state(false);

  async function revealSaved() {
    if (!existing?.identity_id) return;
    const s = await revealIdentity(existing.identity_id, `Show the saved password for "${form.label}"`);
    if (s?.password != null) {
      password = s.password;
      showPassword = true;
    }
  }

  async function chooseKeyFile() {
    const f = await open({ multiple: false, directory: false, title: "Choose a private key file" });
    if (typeof f === "string") keyFile = f;
  }

  function credentials(): HostCredentials {
    // Telnet logs in inside the terminal; nothing is stored for it.
    if (mode === "ask" || form.protocol === "telnet") return { mode: "ask" };
    if (mode === "keychain") {
      if (!identityId) throw new Error("Choose an identity from the Keychain");
      return { mode: "identity", identity_id: identityId };
    }
    let auth: InlineAuth;
    if (mode === "password") {
      auth = { type: "password", password: password || null };
    } else {
      switch (keySource) {
        case "keep":
          auth = { type: "private_key", private_key: null, passphrase: passphrase || null };
          break;
        case "manager":
          if (!managerKeyId) throw new Error("Choose a key from the Key Manager");
          auth = { type: "key", key_id: managerKeyId };
          break;
        case "generate":
          auth = { type: "generate_key" };
          break;
        case "file":
          if (!keyFile) throw new Error("Choose a key file");
          auth = { type: "key_file", path: keyFile, passphrase: passphrase || null };
          break;
        case "paste":
          auth = { type: "private_key", private_key: keyText || null, passphrase: passphrase || null };
          break;
        case "agent":
          auth = { type: "agent" };
          break;
      }
    }
    return {
      mode: "inline",
      username,
      auth,
      save_to_keychain: saveToKeychain ? keychainLabel.trim() || `${username}@${form.label}` : null,
    };
  }

  // -- jump hosts ------------------------------------------------------------

  // Hosts whose own chain passes through this one would create a loop.
  function reachesThis(startId: Uuid): boolean {
    const seen = new Set<Uuid>();
    let cur: Uuid | undefined = startId;
    while (cur && !seen.has(cur)) {
      if (cur === id) return true;
      seen.add(cur);
      cur = vaultStore.hostById.get(cur)?.data?.jump_host_id;
    }
    return false;
  }
  /** What the host's groups would give it, shown so an empty field never hides a jump or proxy. */
  const groupJump = $derived.by(() => {
    const j = vaultStore.groupDefault(form, "default_jump_host_id") as Uuid | undefined;
    return j && j !== id ? j : undefined;
  });
  const groupJumpLabel = $derived(groupJump ? (vaultStore.hostById.get(groupJump)?.data?.label ?? "(missing)") : "");
  const groupProxy = $derived(vaultStore.groupDefault(form, "proxy_id") as Uuid | undefined);
  const groupProxyName = $derived(groupProxy ? (vaultStore.proxyById.get(groupProxy)?.data?.name ?? "(missing)") : "");
  const DIRECT = "direct";
  // An empty jump field means "connect directly", even in a group with a jump
  // host; using the group's one is a choice of its own in the list.
  const GROUP_JUMP = "group";
  const jumpChoices = $derived([
    ...(groupJump ? [{ value: GROUP_JUMP, label: `Group default: ${groupJumpLabel}`, detail: `from group "${form.group}"` }] : []),
    ...hostOptions(vaultStore.hosts, (h) => h.id !== id && !(id && reachesThis(h.id))),
  ]);
  const jumpValue = () => form.jump_host_id ?? (groupJump && !form.no_group_jump ? GROUP_JUMP : "");
  const setJump = (v: string) => {
    form.no_group_jump = !v && !!groupJump;
    form.jump_host_id = v && v !== GROUP_JUMP ? v : undefined;
  };
  const proxyValue = () => form.proxy_id ?? (form.no_group_proxy && groupProxy ? DIRECT : "");
  const setProxy = (v: string) => {
    form.no_group_proxy = v === DIRECT;
    form.proxy_id = v && v !== DIRECT ? v : undefined;
  };
  /** The jump in effect: the host's own, else its group's unless opted out. */
  const firstJump = $derived(form.jump_host_id ?? (form.no_group_jump ? undefined : groupJump));
  const groupChoices = $derived(groupOptions(vaultStore.hosts, vaultStore.groups));

  /** "jump2 → jump1 → this host", outermost first. */
  const chainLabel = $derived.by(() => {
    const names: string[] = [];
    const seen = new Set<Uuid>(id ? [id] : []);
    let cur = firstJump;
    while (cur && !seen.has(cur)) {
      seen.add(cur);
      const h = vaultStore.hostById.get(cur)?.data;
      if (!h) break;
      names.unshift(h.label);
      cur = vaultStore.effectiveJump(h, cur);
    }
    return names.length ? `${names.join(" → ")} → ${form.label || "this host"}` : "";
  });

  const jumpMissingIdentity = $derived.by(() => {
    const seen = new Set<Uuid>(id ? [id] : []);
    let cur = firstJump;
    while (cur && !seen.has(cur)) {
      seen.add(cur);
      const h = vaultStore.hostById.get(cur)?.data;
      if (!h) return null;
      if (!vaultStore.effectiveIdentity(h)) return h.label;
      cur = vaultStore.effectiveJump(h, cur);
    }
    return null;
  });

  const colors = ["#7B61FF", "#3DDC84", "#FFB020", "#FF5C5C", "#38BDF8", "#F472B6"];

  // -- tabs -------------------------------------------------------------------

  type Tab = "connection" | "route" | "organise" | "automation";
  const TABS: { id: Tab; label: string }[] = [
    { id: "connection", label: "Connection" },
    { id: "route", label: "Route" },
    { id: "organise", label: "Organise" },
    { id: "automation", label: "Automation" },
  ];
  let activeTab = $state<Tab>("connection");

  // Problems worth a glance before switching tabs: shown under the tab strip
  // regardless of which one is open, in addition to where the field itself is.
  const warnings = $derived([jumpMissingIdentity ? `"${jumpMissingIdentity}" has no saved credentials.` : null].filter((w): w is string => !!w));

  // -- test connection ---------------------------------------------------------
  // Reads the saved host record, so it needs this host saved already; testing
  // unsaved address/port changes would need a new backend command this
  // environment has no way to compile (no webkit/gtk dev libs here).
  let testing = $state(false);
  let moshInstalled = $state<boolean | null>(null);
  api.mosh.available().then((ok) => (moshInstalled = ok), () => (moshInstalled = null));

  async function testConnection() {
    if (!id) return;
    testing = true;
    try {
      await vaultStore.checkHealth([id]);
    } finally {
      testing = false;
    }
  }
  const health = $derived(id ? vaultStore.health[id] : undefined);

  // -- tunnels that start automatically with this host --------------------
  const hostForwards = $derived(id ? vaultStore.forwards.filter((f) => f.data?.host_id === id) : []);

  async function toggleAutoStart(f: (typeof hostForwards)[number]) {
    if (!f.data) return;
    await vaultStore.saveForward(f.id, { ...f.data, auto_start: !f.data.auto_start }, f.rev);
  }

  // This host's terminal look; empty fields follow the settings.
  let profTheme = $state(existing?.profile?.theme ?? "");
  let profSize = $state<number | null>(existing?.profile?.font_size ?? null);
  let profScroll = $state<number | null>(existing?.profile?.scrollback ?? null);

  // Port knocking: the sequence is typed as text ("7000, 8000:udp") and stored as steps.
  const knockFrom = existing?.port_knocking;
  let knockOn = $state(knockFrom?.enabled ?? false);
  let knockText = $state(formatSequence(knockFrom?.sequence ?? []));
  let knockInter = $state<number | string>(knockFrom?.inter_knock_delay_ms ?? INTER_KNOCK_DEFAULT);
  let knockPost = $state<number | string>(knockFrom?.post_knock_delay_ms ?? POST_KNOCK_DEFAULT);
  const knockErrors = $derived(knockProblems(knockText, knockInter, knockPost, knockOn));
  const knockSeqError = $derived(knockOn && knockText.trim() !== "" ? (parseSequence(knockText).ok ? null : (parseSequence(knockText) as { error: string }).error) : null);
  const knockApplies = $derived(form.protocol !== "telnet" && form.protocol !== "rdp" && form.protocol !== "ftp" && form.protocol !== "command" && form.protocol !== "vnc");
  // A test is sent straight from this computer, so it says nothing about a host reached through a proxy or a jump host.
  const knockTestBlocked = $derived(!form.hostname.trim() ? "Enter the host's address first" : form.proxy_id || form.jump_host_id ? "A test is sent directly from this computer, so it can't check a host reached through a proxy or a jump host" : knockErrors.length ? knockErrors[0] : "");
  let knockLog = $state<string[]>([]);
  let knockTesting = $state(false);
  let knockResult = $state<{ ok: boolean; text: string } | null>(null);
  async function testKnock() {
    const parsed = parseSequence(knockText);
    if (!parsed.ok) return;
    const context = `knock-test-${crypto.randomUUID()}`;
    knockLog = [];
    knockResult = null;
    knockTesting = true;
    const un = await api.onKnockProgress((p) => p.context === context && (knockLog = [...knockLog, p.message]));
    try {
      await api.testPortKnock(context, form.hostname, { enabled: true, sequence: parsed.steps, inter_knock_delay_ms: Number(knockInter), post_knock_delay_ms: Number(knockPost) });
      knockResult = { ok: true, text: "The sequence was sent. Now try connecting: a knock can't tell whether the firewall opened the port." };
    } catch (e) {
      knockResult = { ok: false, text: errorMessage(e) };
    } finally {
      un();
      knockTesting = false;
    }
  }

  let wakeNote = $state("");
  async function sendWake() {
    wakeNote = "";
    try {
      await api.wakeOnLan(normalizeMac(form.wol_mac ?? "") ?? "", form.wol_broadcast?.trim() ?? "");
      wakeNote = "Sent. The machine may take a minute to start.";
    } catch (e) {
      wakeNote = errorMessage(e);
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    busy = true;
    try {
      form.tags = tags.split(",").map((t) => t.trim()).filter(Boolean);
      form.jump_host_id = form.jump_host_id || undefined;
      form.environment = form.environment || undefined;
      form.startup_command = form.startup_command?.trim() || undefined;
      if (form.auto_tmux) {
        const a = form.auto_tmux;
        // A name tmux would change, or a socket that is not a plain name, is refused here instead of failing at connect time.
        a.session = (a.session ?? "").trim();
        a.socket = (a.socket ?? "").trim();
        if (a.session && (/[.:\\\x00-\x1f\x7f]/.test(a.session) || a.session.length > 100)) return void (error = "The tmux session name cannot contain '.', ':' or '\\'.");
        if (a.socket && !/^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$/.test(a.socket)) return void (error = "The tmux socket name may contain letters, digits, '.', '_' and '-'.");
        if (!a.enabled && !a.session && !a.socket && !a.mouse) form.auto_tmux = undefined;
      }
      form.profile = cleanProfile({ theme: profTheme || undefined, font_size: profSize ?? undefined, scrollback: profScroll ?? undefined });
      form.completion = hostMode(form.completion);
      if (form.protocol === "rdp") {
        form.rdp = { ...(form.rdp ?? emptyRdp()), domain: form.rdp?.domain?.trim() || undefined };
      } else {
        form.rdp = undefined;
      }
      form.mosh = form.protocol === "rdp" || form.protocol === "ftp" || form.protocol === "vnc" || form.protocol === "command" ? undefined : form.mosh;
      form.expect = (form.expect ?? []).map((s) => ({ wait: s.wait.trim(), send: s.send.trim(), ...(s.timeout_secs ? { timeout_secs: Number(s.timeout_secs) } : {}) })).filter((s) => s.wait || s.send);
      const expectBad = expectProblem(form.expect);
      if (expectBad) throw new Error(expectBad);
      if (!form.expect.length) form.expect = undefined;
      for (const [field, what] of [["hook_before", "before connecting"], ["hook_after", "after closing"]] as const) {
        const text = form[field]?.trim();
        const probe = text ? renderCommand(text, { host: "host.example", user: "user", id: "id-1" }) : null;
        if (probe && !probe.ok) throw new Error(`The command ${what}: ${probe.error}`);
        form[field] = text || undefined;
      }
      form.connect_command = form.protocol === "command" ? form.connect_command?.trim() || undefined : undefined;
      if (form.protocol === "command") {
        // The command is checked as it will be run, with placeholder values, so a typo shows now and not at connect time.
        const probe = renderCommand(form.connect_command ?? "", { host: "host.example", user: "user", id: "id-1" });
        if (!probe.ok) throw new Error(probe.error.replace("This host has no", "This command needs the"));
      }
      {
        const seq = parseSequence(knockText);
        if (knockOn && knockErrors.length) throw new Error(`Port knocking: ${knockErrors[0]}`);
        // Switched off, a well-formed sequence is kept for later; one that isn't is dropped rather than saved broken.
        form.port_knocking = knockApplies && (knockOn || (seq.ok && knockText.trim()))
          ? {
              enabled: knockOn,
              sequence: seq.ok ? seq.steps : [],
              inter_knock_delay_ms: Number(knockInter) >= INTER_KNOCK_MIN && Number(knockInter) <= INTER_KNOCK_MAX ? Number(knockInter) : INTER_KNOCK_DEFAULT,
              post_knock_delay_ms: Number(knockPost) >= 0 && Number(knockPost) <= POST_KNOCK_MAX ? Number(knockPost) : POST_KNOCK_DEFAULT,
            }
          : undefined;
      }
      form.vnc = form.protocol === "vnc" ? { ssh_tunnel: form.vnc?.ssh_tunnel ?? true, ssh_port: form.vnc?.ssh_port || 22 } : undefined;
      const mac = form.wol_mac?.trim() ? normalizeMac(form.wol_mac) : null;
      if (form.wol_mac?.trim() && !mac) throw new Error("The MAC address for Wake-on-LAN isn't valid. Use six pairs of hex digits, like 00:1A:2B:3C:4D:5E.");
      if (!validBroadcast(form.wol_broadcast ?? "")) throw new Error("The Wake-on-LAN broadcast address should be an IPv4 address such as 192.168.1.255, or empty.");
      form.wol_mac = mac ?? undefined;
      form.wol_broadcast = form.wol_broadcast?.trim() || undefined;
      if (form.protocol === "rdp" || form.protocol === "telnet" || form.protocol === "ftp" || form.protocol === "command") form.file_protocol = undefined;
      form.ftp = form.protocol === "ftp" ? (form.ftp ?? emptyFtp()) : undefined;
      form.environment = envChoice === "custom" ? customEnv.trim() || undefined : envChoice || undefined;
      form.proxy_id = form.proxy_id || undefined;
      form.no_group_jump = (!form.jump_host_id && form.no_group_jump) || undefined;
      form.no_group_proxy = (!form.proxy_id && form.no_group_proxy) || undefined;
      form.keepalive_secs = form.keepalive_secs == null || (form.keepalive_secs as unknown) === "" ? undefined : Number(form.keepalive_secs);
      const custom: Record<string, string> = {};
      for (const line of customFields.split("\n")) {
        const at = line.indexOf("=");
        if (at > 0) custom[line.slice(0, at).trim()] = line.slice(at + 1).trim();
      }
      form.custom = Object.keys(custom).length ? custom : undefined;
      const out = await vaultStore.saveHostWithCredentials(id, $state.snapshot(form), credentials(), baseRev, sudoCredentials());
      password = keyText = passphrase = sudoPassword = "";
      if (out.public_key) generatedKey = out.public_key;
      else ui.modal = null;
    } catch (err) {
      error = errorMessage(err);
      activeTab = "connection";
    } finally {
      busy = false;
    }
  }

  async function copyKey() {
    if (!generatedKey) return;
    await writeText(generatedKey);
    copied = true;
  }

  const modes: { value: Mode; label: string; icon: typeof Lock }[] = [
    { value: "password", label: "Password", icon: Lock },
    { value: "key", label: "SSH key", icon: KeyRound },
    { value: "keychain", label: "Credential", icon: Users },
    { value: "ask", label: "Ask", icon: HelpCircle },
  ];
  const sources: { value: KeySource; label: string; icon: typeof Lock; show: boolean }[] = [
    { value: "keep", label: "Saved key", icon: Check, show: hasSavedKey },
    { value: "manager", label: "Key Manager", icon: KeyRound, show: true },
    { value: "generate", label: "Generate", icon: Sparkles, show: true },
    { value: "file", label: "From file", icon: FileKey, show: true },
    { value: "paste", label: "Paste", icon: KeyRound, show: true },
    { value: "agent", label: "ssh-agent", icon: Bot, show: true },
  ];
</script>

<Modal title={generatedKey ? "Install your new key" : id ? "Edit host" : "New host"} onclose={() => (ui.modal = null)} width="max-w-xl" confirmClose={dirty && !generatedKey ? DISCARD : null}>
  {#if generatedKey}
    <div class="space-y-3 text-sm">
      <p>
        A new Ed25519 key was created and saved for <strong>{form.label}</strong>. Add this public key to
        <code class="rounded bg-base px-1">~/.ssh/authorized_keys</code> on the server, then connect.
      </p>
      <div class="rounded-md border border-line bg-base p-3 font-mono text-xs break-all">{generatedKey}</div>
      <p class="text-xs text-fg-muted">
        For example, log in to the server another way and run:
        <code class="mt-1 block rounded bg-base px-2 py-1 font-mono break-all">echo '{generatedKey}' &gt;&gt; ~/.ssh/authorized_keys</code>
      </p>
    </div>
  {:else}
    <form id="host-form" onsubmit={save} class="min-h-[28rem] space-y-5">
      <div class="flex gap-1 rounded-lg border border-line bg-base p-1 text-sm" role="tablist">
        {#each TABS as t (t.id)}
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === t.id}
            class="flex-1 rounded-md px-3 py-1.5 font-medium transition-colors {activeTab === t.id ? 'bg-accent text-white shadow-sm' : 'text-fg-muted hover:bg-panel-hover hover:text-fg'}"
            onclick={() => (activeTab = t.id)}
          >
            {t.label}
          </button>
        {/each}
      </div>

      {#if error}
        <p class="rounded-md border border-danger/30 bg-danger/10 px-3 py-2 text-sm text-danger">{error}</p>
      {/if}
      {#each warnings as w (w)}
        <p class="rounded-md border border-warning/30 bg-warning/10 px-3 py-2 text-sm text-warning">{w}</p>
      {/each}

      {#if activeTab === "connection"}
      <!-- Address -->
      <div class="grid grid-cols-6 gap-3">
        <div class="col-span-6">
          <label class="label" for="h-label">Label</label>
          <!-- svelte-ignore a11y_autofocus -->
          <input id="h-label" class="input" bind:value={form.label} required placeholder="prod-db-01" autofocus={!id} />
        </div>
        <div class="col-span-4">
          <label class="label" for="h-host">Hostname or IP</label>
          <input id="h-host" class="input font-mono" bind:value={form.hostname} required placeholder="10.0.0.5" spellcheck="false" />
        </div>
        <div class="col-span-2">
          <label class="label" for="h-port">Port</label>
          <input id="h-port" class="input font-mono" type="number" min="1" max="65535" bind:value={form.port} required />
        </div>
        <div class="col-span-6">
          <label class="label" for="h-proto">Protocol</label>
          <select
            id="h-proto"
            class="input"
            value={["telnet", "rdp", "vnc", "ftp", "command"].includes(form.protocol ?? "") ? form.protocol : "ssh"}
            onchange={(e) => {
              const v = e.currentTarget.value;
              form.protocol = v === "ssh" ? undefined : v;
              // Move the port only if it is still the old protocol's default.
              const defaults: Record<string, number> = { ssh: 22, telnet: 23, rdp: 3389, vnc: 5900, ftp: 21 };
              if (Object.values(defaults).includes(form.port)) form.port = defaults[v];
              if (v === "rdp") form.rdp ??= emptyRdp();
              if (v === "ftp") form.ftp ??= emptyFtp();
              if (v === "vnc") form.vnc ??= emptyVnc();
            }}
          >
            <option value="ssh">SSH</option>
            <option value="rdp">Remote Desktop (RDP)</option>
            <option value="vnc">VNC (through SSH by default)</option>
            <option value="command">A command (AWS SSM, gcloud, Teleport, kubectl…)</option>
            <option value="ftp">FTP / FTPS (files only)</option>
            <option value="telnet">Telnet (unencrypted, for network gear)</option>
          </select>
          {#if form.protocol !== "telnet" && form.protocol !== "rdp" && form.protocol !== "ftp"}
            <div class="mt-4">
              <label class="label" for="h-files">File browser uses</label>
              <select id="h-files" class="input" value={form.file_protocol ?? ""} onchange={(e) => (form.file_protocol = e.currentTarget.value === "scp" ? "scp" : undefined)}>
                <option value="">SFTP (default)</option>
                <option value="scp">SCP (the server has no SFTP)</option>
              </select>
            </div>
            <label class="mt-4 flex cursor-pointer items-start gap-3 rounded-lg border border-line bg-base/40 p-3 text-sm">
              <input type="checkbox" class="mt-1 shrink-0" checked={!!form.mosh} onchange={(e) => (form.mosh = e.currentTarget.checked || undefined)} />
              <span class="min-w-0">
                <span class="font-medium">Use Mosh</span>
                <span class="mt-0.5 block text-xs leading-relaxed text-fg-muted">
                  Keeps the session alive across network changes and sleep. Needs <code>mosh-server</code> on the host and
                  <code>mosh-client</code> on this computer, and UDP ports 60000–61000 open to the host.
                  {#if moshInstalled === false}<span class="text-warning">mosh-client wasn't found on this computer.</span>{/if}
                </span>
              </span>
            </label>
          {/if}
          {#if form.protocol === "ftp" && form.ftp}
            <div class="mt-3 grid grid-cols-2 gap-3 rounded-lg border border-line bg-base/40 p-3">
              <div>
                <label class="label" for="h-ftp-tls">Encryption</label>
                <select
                  id="h-ftp-tls"
                  class="input text-xs"
                  value={form.ftp.tls}
                  onchange={(e) => {
                    const v = e.currentTarget.value as FtpTls;
                    if (!form.ftp) return;
                    // Implicit FTPS conventionally lives on 990; follow the port only while it is still a default.
                    if (v === "implicit" && form.port === 21) form.port = 990;
                    else if (v !== "implicit" && form.port === 990) form.port = 21;
                    form.ftp.tls = v;
                  }}
                >
                  <option value="explicit">Explicit TLS (FTPES, recommended)</option>
                  <option value="implicit">Implicit TLS (FTPS, port 990)</option>
                  <option value="none">None (UNENCRYPTED)</option>
                </select>
              </div>
              <label class="flex items-center gap-2 self-end pb-2 text-xs">
                <input type="checkbox" class="accent-input" checked={form.ftp.anonymous} onchange={(e) => form.ftp && (form.ftp.anonymous = e.currentTarget.checked)} />
                <span>Anonymous (no user name or password)</span>
              </label>
              {#if form.ftp.tls === "none"}
                <p class="col-span-2 text-xs text-warning">
                  Plain FTP sends everything, including your password and the files, readable by anyone on the path between you and the server.
                  Use it only on a network you trust.
                </p>
              {/if}
              <div class="col-span-2 text-xs text-fg-muted">
                {#if form.ftp.tls !== "none"}
                  {#if form.ftp.cert_sha256}
                    <div>Server certificate trusted: <span class="font-mono break-all">{formatFingerprint(form.ftp.cert_sha256)}</span></div>
                    <button type="button" class="mt-1 text-accent hover:underline" onclick={() => form.ftp && (form.ftp.cert_sha256 = undefined)}>Forget it (you'll be asked again next time)</button>
                  {:else}
                    The server's certificate is shown the first time you connect, and trusted from then on. A different one later is refused until you say otherwise.
                  {/if}
                {/if}
                <div class="mt-1">Credentials below must be a user name and password (unless anonymous). Jump hosts and proxies aren't used for FTP. Open it from the Files view or by double-clicking the host.</div>
              </div>
            </div>
          {/if}
          {#if form.protocol === "rdp" && form.rdp}
            <div class="mt-3 grid grid-cols-2 gap-3 rounded-lg border border-line bg-base/40 p-3">
              <div>
                <label class="label" for="h-rdp-domain">Domain <span class="font-normal text-fg-muted">(optional)</span></label>
                <input id="h-rdp-domain" class="input font-mono text-xs" bind:value={form.rdp.domain} placeholder="CORP" spellcheck="false" />
              </div>
              <div>
                <label class="label" for="h-rdp-size">Screen size</label>
                <select
                  id="h-rdp-size"
                  class="input text-xs"
                  value={`${form.rdp.width}x${form.rdp.height}`}
                  onchange={(e) => {
                    const [w, h] = e.currentTarget.value.split("x").map(Number);
                    if (form.rdp) [form.rdp.width, form.rdp.height] = [w, h];
                  }}
                >
                  {#each RDP_SIZES as s (s.label)}<option value={`${s.width}x${s.height}`}>{s.label}</option>{/each}
                </select>
              </div>
              <div>
                <label class="label" for="h-rdp-depth">Colours</label>
                <select id="h-rdp-depth" class="input text-xs" value={String(form.rdp.color_depth)} onchange={(e) => form.rdp && (form.rdp.color_depth = e.currentTarget.value === "16" ? 16 : 32)}>
                  <option value="32">True colour (32-bit)</option>
                  <option value="16">High colour (16-bit, less data)</option>
                </select>
              </div>
              <div>
                <label class="label" for="h-rdp-sec">Sign-in security</label>
                <select id="h-rdp-sec" class="input text-xs" bind:value={form.rdp.security}>
                  <option value="auto">Automatic (recommended)</option>
                  <option value="nla">Require NLA</option>
                  <option value="tls">TLS only</option>
                </select>
              </div>
              <div class="col-span-2 text-xs text-fg-muted">
                {#if form.rdp.cert_sha256}
                  <div>Server certificate trusted: <span class="font-mono break-all">{formatFingerprint(form.rdp.cert_sha256)}</span></div>
                  <button type="button" class="mt-1 text-accent hover:underline" onclick={() => form.rdp && (form.rdp.cert_sha256 = undefined)}>Forget it (you'll be asked again next time)</button>
                {:else}
                  The server's certificate is shown the first time you connect, and trusted from then on. A different one later is refused until you say otherwise.
                {/if}
                <div class="mt-1">Credentials below must be a user name and password. Jump hosts and proxies aren't used for Remote Desktop.</div>
              </div>
            </div>
          {/if}
          {#if form.protocol === "command"}
            <div class="mt-3 space-y-2 rounded-lg border border-line bg-base/40 p-3" data-testid="command-options">
              <label class="label" for="h-cmd">Command to run on this computer</label>
              <input id="h-cmd" class="input font-mono text-xs" bind:value={form.connect_command} placeholder="aws ssm start-session --target {'{id}'}" spellcheck="false" autocomplete="off" />
              <div class="flex items-center gap-2 text-xs text-fg-muted">
                <label for="h-cmd-preset">Start from</label>
                <select id="h-cmd-preset" class="input w-auto py-1 text-xs" onchange={(e) => { if (e.currentTarget.value) form.connect_command = e.currentTarget.value; e.currentTarget.value = ""; }}>
                  <option value="">Choose…</option>
                  {#each COMMAND_PRESETS as p (p.label)}<option value={p.command}>{p.label}</option>{/each}
                </select>
              </div>
              <p class="text-xs text-fg-muted">Opening the host runs this in a local terminal, after asking you to approve the exact command. <code>{'{host}'}</code>, <code>{'{user}'}</code> and <code>{'{id}'}</code> (the id an import gave the machine) are replaced by this host's values, and only when they are safe to put on a command line. The terminal's shell does the rest, so its sign-in, tunnels and tools are used as they are.</p>
            </div>
          {/if}
          {#if form.protocol === "vnc" && form.vnc}
            <div class="mt-3 space-y-3 rounded-lg border border-line bg-base/40 p-3" data-testid="vnc-options">
              <label class="flex items-start gap-2 text-sm">
                <input type="checkbox" class="mt-0.5 accent-input" bind:checked={form.vnc.ssh_tunnel} />
                <span>
                  Connect through SSH
                  <span class="block text-xs text-fg-muted">Signs in over SSH to this machine (with the credentials below, and its jump host or proxy) and reaches the VNC port from there. VNC's own password scheme is weak and the picture is not encrypted, so leave this on unless the network is trusted.</span>
                </span>
              </label>
              {#if form.vnc.ssh_tunnel}
                <div class="w-32">
                  <label class="label" for="h-vnc-ssh">SSH port</label>
                  <input id="h-vnc-ssh" class="input font-mono" type="number" min="1" max="65535" bind:value={form.vnc.ssh_port} />
                </div>
              {/if}
              <p class="text-xs text-fg-muted">The port above is the VNC port (5900 for display :0, 5901 for :1). The VNC password is asked for when you connect and is not saved.</p>
            </div>
          {/if}
          {#if form.protocol === "telnet"}
            <p class="mt-1 text-xs text-warning">
              Telnet sends everything, including passwords, in clear text. You log in inside the terminal; nothing is saved
              for it. Credentials, jump hosts, proxies and SFTP don't apply.
            </p>
          {/if}
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
        <button type="button" class="btn-secondary py-1.5 text-xs" disabled={!id || testing} title={id ? undefined : "Save the host first"} onclick={testConnection}>
          {#if testing}<Loader2 size={13} class="animate-spin" /> Testing…{:else}<Wifi size={13} /> Test connection{/if}
        </button>
        {#if !id}
          <span class="text-xs text-fg-muted">Available once the host is saved.</span>
        {:else if health}
          <span class="text-xs {health.state === 'up' ? 'text-success' : health.state === 'down' ? 'text-danger' : 'text-fg-muted'}">
            {#if health.state === "up"}Reachable in {health.latency_ms} ms{#if health.banner} · {health.banner}{/if}
            {:else if health.state === "down"}Unreachable: {health.reason}
            {:else}Behind a jump host; the jump itself wasn't probed{/if}
          </span>
        {/if}
      </div>

      {#if form.protocol !== "telnet"}
      <!-- Credentials -->
      <div class="rounded-lg border border-line bg-base/40 p-4">
        <div class="mb-3 flex items-center justify-between">
          <span class="text-sm font-semibold">Credentials</span>
        </div>
        <div class="mb-4 grid grid-cols-4 gap-1 rounded-lg border border-line bg-base p-1 text-xs" role="tablist">
          {#each modes as m (m.value)}
            <button
              type="button"
              role="tab"
              aria-selected={mode === m.value}
              class="flex items-center justify-center gap-1.5 rounded-md px-2 py-1.5 font-medium transition-colors {mode === m.value ? 'bg-accent text-white shadow-sm' : 'text-fg-muted hover:bg-panel-hover hover:text-fg'}"
              onclick={() => (mode = m.value)}
            >
              <m.icon size={13} />
              {m.label}
            </button>
          {/each}
        </div>

        {#if mode === "password" || mode === "key"}
          <div class="space-y-3">
            <div>
              <label class="label" for="h-user">Username</label>
              <input id="h-user" class="input font-mono" bind:value={username} required placeholder="root" autocomplete="off" spellcheck="false" />
            </div>

            {#if mode === "password"}
              <div>
                <div class="mb-1 flex items-end justify-between">
                  <label class="label mb-0" for="h-pw">Password</label>
                  {#if hasSavedPassword && !password}
                    <button type="button" class="btn-ghost py-0.5 text-xs" onclick={revealSaved}><Eye size={12} /> Reveal saved</button>
                  {/if}
                </div>
                <div class="relative">
                  <input
                    id="h-pw"
                    class="input pr-10"
                    type={showPassword ? "text" : "password"}
                    bind:value={password}
                    autocomplete="new-password"
                    required={!hasSavedPassword}
                    placeholder={hasSavedPassword ? "Saved. Leave empty to keep it." : ""}
                  />
                  <button
                    type="button"
                    class="absolute right-2 top-1/2 -translate-y-1/2 text-fg-muted hover:text-fg"
                    onclick={() => (showPassword = !showPassword)}
                    aria-label={showPassword ? "Hide password" : "Show password"}
                  >
                    {#if showPassword}<EyeOff size={15} />{:else}<Eye size={15} />{/if}
                  </button>
                </div>
              </div>
            {:else}
              <div>
                <span class="label">Key</span>
                <div class="flex flex-wrap gap-1.5">
                  {#each sources.filter((s) => s.show) as s (s.value)}
                    <button
                      type="button"
                      class="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-xs {keySource === s.value ? 'border-accent bg-accent/15 text-fg' : 'border-line text-fg-muted hover:bg-panel-hover'}"
                      onclick={() => (keySource = s.value)}
                    >
                      <s.icon size={12} />
                      {s.label}
                    </button>
                  {/each}
                </div>
              </div>

              {#if keySource === "keep"}
                <p class="text-xs text-fg-muted">The saved private key stays as it is.</p>
              {:else if keySource === "manager"}
                {#if managerKeys.length === 0}
                  <p class="text-xs text-fg-muted">The Key Manager has no private keys yet. Add one under <strong>Keys</strong>.</p>
                {:else}
                  <select class="input" bind:value={managerKeyId} required aria-label="Key">
                    <option value="" disabled>Choose a key…</option>
                    {#each managerKeys as k (k.id)}
                      <option value={k.id}>{k.data!.name} · {k.data!.algorithm} · {k.data!.fingerprint.slice(7, 19)}…</option>
                    {/each}
                  </select>
                {/if}
              {:else if keySource === "generate"}
                <p class="text-xs text-fg-muted">
                  A new Ed25519 key is created when you save. You'll get its public key to add to the server.
                </p>
              {:else if keySource === "file"}
                <div class="flex items-center gap-2">
                  <div class="input flex-1 truncate font-mono text-xs {keyFile ? '' : 'text-fg-muted'}" title={keyFile ?? ""}>
                    {keyFile ?? "No file chosen, for example ~/.ssh/id_ed25519"}
                  </div>
                  <button type="button" class="btn-secondary" onclick={chooseKeyFile}><FileKey size={14} /> Choose…</button>
                </div>
                <p class="text-xs text-fg-muted">The key is copied into the encrypted vault, so it syncs to your other computers.</p>
              {:else if keySource === "paste"}
                <textarea
                  class="input font-mono text-xs"
                  rows="5"
                  bind:value={keyText}
                  placeholder="-----BEGIN OPENSSH PRIVATE KEY-----"
                  spellcheck="false"
                  required
                ></textarea>
              {:else}
                <p class="text-xs text-fg-muted">Keys come from the ssh-agent running on each computer. Use this for hardware keys (YubiKey and other FIDO2 keys, smart cards); Settings shows which agent and keys are found.</p>
              {/if}

              {#if keySource === "keep" || keySource === "file" || keySource === "paste"}
                <div>
                  <label class="label" for="h-pass">Key passphrase {keySource === "keep" ? "(leave empty to keep)" : "(if any)"}</label>
                  <input id="h-pass" class="input" type="password" bind:value={passphrase} autocomplete="off" />
                </div>
              {/if}
            {/if}

            <label class="flex items-center gap-2 text-xs text-fg-muted">
              <input type="checkbox" class="accent-input" bind:checked={saveToKeychain} />
              Also save to Credentials so other hosts can use them
            </label>
            {#if saveToKeychain}
              <input class="input text-sm" bind:value={keychainLabel} placeholder={`${username || "user"}@${form.label || "host"}`} aria-label="Keychain label" />
            {/if}
          </div>
        {:else if mode === "keychain"}
          {#if keychainChoices.length === 0}
            <p class="text-sm text-fg-muted">
              The Keychain is empty. Choose <strong>Password</strong> or <strong>SSH key</strong> above, and tick "Also save to
              Credentials" to add one.
            </p>
          {:else}
            <label class="label" for="h-identity">Identity</label>
            <select id="h-identity" class="input" bind:value={identityId} required>
              <option value="" disabled>Choose an identity…</option>
              {#each keychainChoices as ident (ident.id)}
                {@const d = ident.data!}
                <option value={ident.id}>
                  {d.label} · {d.username} · {d.auth.type === "password" ? "password" : d.auth.type === "agent" ? "agent" : "key"}
                </option>
              {/each}
            </select>
          {/if}
        {:else}
          <p class="text-sm text-fg-muted">Nothing is saved. You'll be asked for a username and password each time you connect.</p>
        {/if}
      </div>
      {/if}

      {#if isSsh && (sudoEnabled || existing?.sudo)}
      <div class="rounded-lg border border-line bg-base/40 p-4" data-testid="host-sudo">
        <label class="mb-2 block text-sm font-semibold" for="h-sudo">Sudo password</label>
        {#if !sudoEnabled}
          <p class="mb-3 text-xs text-warning">Not used on this computer: sudo passwords are turned off under Settings → Connections.</p>
        {/if}
        {#if form.mosh}
          <p class="text-xs text-fg-muted">
            Not available with Mosh, which draws the screen itself, so SSHVault can't watch for sudo's prompt. Switch Mosh off to use it.
          </p>
        {:else}
          <div class="space-y-3">
            <select id="h-sudo" class="input" value={sudoOn ? "ask" : "off"} onchange={(e) => setSudo(e.currentTarget.value === "ask")}>
              <option value="off">Off</option>
              <option value="ask">Ask before filling</option>
            </select>
            {#if sudoOn}
              <div>
                <label class="label" for="h-sudo-source">Password to fill</label>
                <select
                  id="h-sudo-source"
                  class="input"
                  value={sudoChoiceValid ? sudoChoice : ""}
                  onchange={(e) => (sudoChoice = e.currentTarget.value as SudoChoice)}
                  required
                >
                  <option value="" disabled>Choose a password…</option>
                  {#if sudoLogin?.password}<option value="login">The login password</option>{/if}
                  <option value="password" disabled={!sudoOwnAllowed}>A separate password for this host</option>
                  <option value="identity">A password from the Keychain</option>
                </select>
                {#if !sudoLogin}
                  <p class="mt-1 text-xs text-fg-muted">A separate password needs a saved login for this host, for its user name.</p>
                {/if}
              </div>
              {#if sudoChoice === "password" && sudoOwnAllowed}
                <div>
                  <label class="label" for="h-sudo-pw">Sudo password for this host</label>
                  <div class="relative">
                    <input
                      id="h-sudo-pw"
                      class="input pr-10"
                      type={showSudoPassword ? "text" : "password"}
                      bind:value={sudoPassword}
                      autocomplete="new-password"
                      required={!hasSavedSudo || sudoOldUser !== null}
                      placeholder={hasSavedSudo ? (sudoOldUser === null ? "Saved. Leave empty to keep it." : `The saved one is for ${sudoOldUser}`) : ""}
                    />
                    <button
                      type="button"
                      class="absolute right-2 top-1/2 -translate-y-1/2 text-fg-muted hover:text-fg"
                      onclick={() => (showSudoPassword = !showSudoPassword)}
                      aria-label={showSudoPassword ? "Hide sudo password" : "Show sudo password"}
                    >
                      {#if showSudoPassword}<EyeOff size={15} />{:else}<Eye size={15} />{/if}
                    </button>
                  </div>
                </div>
              {:else if sudoChoice === "identity"}
                {#if sudoChoices.length === 0}
                  <p class="text-xs text-fg-muted">The Keychain has no password credentials. Add one under <strong>Credentials</strong>.</p>
                {:else}
                  <select class="input" bind:value={sudoIdentityId} required aria-label="Keychain password for sudo">
                    <option value="" disabled>Choose a credential…</option>
                    {#each sudoChoices as ident (ident.id)}
                      <option value={ident.id}>{ident.data!.label} · {ident.data!.username}</option>
                    {/each}
                  </select>
                {/if}
                {#if sudoOtherUser !== null}
                  <p class="text-xs text-warning">This credential is for another user. It is only filled when its user name is the login's, {sudoOtherUser}.</p>
                {/if}
              {/if}
              <p class="text-xs text-warning">Before sending, SSHVault asks the server whether sudo is really waiting. A server or account that someone else got into can lie about that.</p>
              <p class="text-xs text-fg-muted">Switching this on applies to the next connection.</p>
            {/if}
          </div>
        {/if}
      </div>
      {/if}

      {/if}

      {#if activeTab === "route"}
      <div class="grid grid-cols-2 gap-x-3 gap-y-4">
        <div class="col-span-2">
          <label class="label" for="h-jump">Jump host</label>
          <Combobox
            id="h-jump"
            options={jumpChoices}
            bind:value={jumpValue, setJump}
            clearable
            placeholder="None, connect directly"
            emptyText="No host matches"
          />
          {#if chainLabel}
            <p class="mt-1 text-xs text-fg-muted">
              Route: {chainLabel}{!form.jump_host_id ? ` (jump host from group "${form.group}"; clear the field to connect directly)` : ""}
            </p>
          {/if}
          {#if jumpMissingIdentity}
            <p class="mt-1 text-xs text-danger">"{jumpMissingIdentity}" has no saved credentials. Jump hosts need them to connect.</p>
          {/if}
        </div>
        <label class="col-span-2 flex cursor-pointer items-start gap-3 rounded-lg border border-line bg-base/40 p-3 text-sm">
          <input type="checkbox" class="mt-1 shrink-0 accent-input" bind:checked={form.forward_agent} />
          <span class="min-w-0">
            <span class="font-medium">Forward ssh-agent</span>
            <span class="mt-0.5 block text-xs leading-relaxed text-fg-muted">
              Lets this host use your local keys, for example to reach another server or git. Anyone with root on the
              host can use them while you're connected, so only enable it for hosts you trust.
            </span>
            {#if form.forward_agent}
              <label class="mt-2 flex cursor-pointer items-start gap-2 text-xs">
                <input type="checkbox" class="mt-0.5 shrink-0 accent-input" bind:checked={form.agent_forward_paused} />
                <span>
                  <span class="font-medium">Start each session with it switched off</span>
                  <span class="block leading-relaxed text-fg-muted">
                    The host can use your keys only while you have switched forwarding on in that session, for as long as you choose.
                  </span>
                </span>
              </label>
            {/if}
          </span>
        </label>
        <div>
          <label class="label" for="h-proxy">Proxy</label>
          <select id="h-proxy" class="input" bind:value={proxyValue, setProxy}>
            <option value="">{groupProxy ? `Group default: ${groupProxyName}` : "None, connect directly"}</option>
            {#if groupProxy}<option value={DIRECT}>None, ignore the group's proxy</option>{/if}
            {#each vaultStore.proxies as p (p.id)}
              <option value={p.id}>{p.data?.name}{p.data?.spec.kind === "command" && !p.data.spec.approved ? " (not approved)" : ""}</option>
            {/each}
          </select>
        </div>
        <div>
          <label class="label" for="h-keepalive">Keep-alive (seconds)</label>
          <input id="h-keepalive" class="input font-mono" type="number" min="0" max="3600" bind:value={form.keepalive_secs} placeholder="30 (0 = off)" />
        </div>
        <label class="col-span-2 flex cursor-pointer items-start gap-3 rounded-lg border border-line bg-base/40 p-3 text-sm">
          <input type="checkbox" class="mt-1 shrink-0 accent-input" bind:checked={form.legacy_algorithms} />
          <span class="min-w-0">
            <span class="font-medium">Allow older algorithms</span>
            <span class="block text-xs text-fg-muted">For old network devices that fail with "no key exchange method in common". Also offers SHA-1 key exchange, AES-CBC ciphers and SHA-1 MACs to this host, after the modern ones. They are weaker: turn it on only for a device you trust, on a network you trust.</span>
          </span>
        </label>
        <label class="col-span-2 flex cursor-pointer items-start gap-3 rounded-lg border border-line bg-base/40 p-3 text-sm">
          <input type="checkbox" class="mt-1 shrink-0 accent-input" bind:checked={form.forward_x11} />
          <span class="min-w-0">
            <span class="font-medium">Forward X11</span>
            <span class="mt-0.5 block text-xs leading-relaxed text-fg-muted">
              Show the host's graphical programs on this computer. Needs an X server here (built into most Linux
              desktops, XQuartz on macOS, VcXsrv or X410 on Windows) and <code>xauth</code> on the host.
            </span>
          </span>
        </label>
        {#if knockApplies}
          <div data-testid="host-knock" class="col-span-2 space-y-2 rounded-lg border border-line bg-base/40 p-3">
            <div class="flex items-center gap-3">
              <span class="label !mb-0 flex-1" id="h-knock-label">Port knocking</span>
              <button
                type="button"
                role="switch"
                aria-checked={knockOn}
                aria-labelledby="h-knock-label"
                data-testid="knock-toggle"
                class="relative h-5 w-9 shrink-0 rounded-full border transition-colors {knockOn ? 'border-accent bg-accent' : 'border-line bg-base'}"
                onclick={() => (knockOn = !knockOn)}
              >
                <span aria-hidden="true" class="absolute top-1/2 h-3.5 w-3.5 -translate-y-1/2 rounded-full transition-all {knockOn ? 'left-[1.1rem] bg-white' : 'left-0.5 bg-fg-muted'}"></span>
              </button>
            </div>
            {#if knockOn}
              <div>
                <label class="mb-0.5 block text-xs text-fg-muted" for="h-knock-seq">Knock sequence</label>
                <input
                  id="h-knock-seq"
                  class="input font-mono text-xs"
                  bind:value={knockText}
                  placeholder="e.g., 7000, 8000:udp, 9000"
                  spellcheck="false"
                  autocomplete="off"
                  aria-invalid={knockSeqError ? "true" : undefined}
                  aria-describedby="h-knock-help"
                />
                {#if knockSeqError}<p class="mt-1 text-xs text-danger" role="alert">{knockSeqError}</p>{/if}
                <p id="h-knock-help" class="mt-1 text-xs text-fg-muted">Ports are knocked in order, over TCP unless you add <code>:udp</code>. For servers that open SSH only after a <code>knockd</code>, <code>fwknop</code> or iptables knock.</p>
              </div>
              <div class="grid grid-cols-2 gap-2">
                <div>
                  <label class="mb-0.5 block text-xs text-fg-muted" for="h-knock-inter">Delay between knocks (ms)</label>
                  <input id="h-knock-inter" type="number" class="input font-mono text-xs" min={INTER_KNOCK_MIN} max={INTER_KNOCK_MAX} step="10" bind:value={knockInter} aria-invalid={knockErrors.some((e) => e.startsWith("The delay")) ? "true" : undefined} />
                </div>
                <div>
                  <label class="mb-0.5 block text-xs text-fg-muted" for="h-knock-post">Wait before SSH connect (ms)</label>
                  <input id="h-knock-post" type="number" class="input font-mono text-xs" min="0" max={POST_KNOCK_MAX} step="50" bind:value={knockPost} aria-invalid={knockErrors.some((e) => e.startsWith("The wait")) ? "true" : undefined} />
                </div>
              </div>
              {#if knockErrors.length && !knockSeqError}<p class="text-xs text-danger" role="alert">{knockErrors[0]}</p>{/if}
              <div class="flex items-center gap-3 text-xs text-fg-muted">
                <button type="button" class="btn-ghost py-1 text-xs" disabled={knockTesting || !!knockTestBlocked} title={knockTestBlocked || "Send the knock sequence now, without connecting"} onclick={() => void testKnock()} data-testid="knock-test">
                  {#if knockTesting}<Loader2 size={12} class="animate-spin" />{/if} Test knock
                </button>
                {#if knockTestBlocked}<span>{knockTestBlocked}</span>{/if}
              </div>
              {#if knockLog.length || knockResult}
                <div class="rounded-md border border-line bg-base p-2 font-mono text-[11px] leading-5 text-fg-muted" role="log" aria-live="polite">
                  {#each knockLog as line, i (i)}<div>{line}</div>{/each}
                  {#if knockResult}<div class={knockResult.ok ? "text-success" : "text-danger"} role={knockResult.ok ? "status" : "alert"}>{knockResult.text}</div>{/if}
                </div>
              {/if}
              <p class="text-xs text-fg-muted">Sent from this computer right before an SSH or file connection that reaches the host directly. Through a SOCKS5 or HTTP proxy, TCP knocks go through the proxy; UDP knocks can't. A host reached through a jump host is not knocked.</p>
            {:else}
              <p class="text-xs text-fg-muted">Open a firewall that hides the SSH port by knocking on closed ports first.</p>
            {/if}
          </div>
        {/if}
      </div>
      {/if}

      {#if activeTab === "organise"}
      <div class="grid grid-cols-2 gap-x-3 gap-y-4">
        <div>
          <label class="label" for="h-env">Environment</label>
          <select id="h-env" class="input" bind:value={envChoice}>
            {#each ENVIRONMENTS as e (e.value)}
              <option value={e.value}>{e.label}</option>
            {/each}
            <option value="custom">Custom…</option>
          </select>
          {#if envChoice === "custom"}
            <input class="input mt-1.5" bind:value={customEnv} placeholder="qa, dr, customer-x" aria-label="Custom environment" />
          {/if}
          {#if envChoice === "production"}
            <p class="mt-1 text-xs text-danger">Marked in red, and bulk actions ask before touching it.</p>
          {/if}
        </div>
        <div>
          <!-- An invisible label keeps the box level with the Environment select next to it. -->
          <span class="label invisible" aria-hidden="true">Favorite</span>
          <label class="input flex cursor-pointer items-center gap-2.5 text-sm">
            <input type="checkbox" class="accent-input" bind:checked={form.favorite} />
            Favorite
          </label>
        </div>
        <div>
          <label class="label" for="h-group">Group</label>
          <Combobox
            id="h-group"
            options={groupChoices}
            bind:value={form.group}
            creatable
            clearable
            createLabel={(q) => `New group “${q}”`}
            placeholder="No group (top level)"
            emptyText="No groups yet. Type a name to create one."
          />
          <p class="mt-1 text-[11px] text-fg-muted">Search or type a new name. Use / to nest, e.g. Production/Databases.</p>
        </div>
        <div>
          <label class="label" for="h-tags">Tags</label>
          <input id="h-tags" class="input" bind:value={tags} placeholder="db, eu-west" />
        </div>
        <div class="col-span-2">
          <span class="label">Colour</span>
          <div class="flex flex-wrap items-center gap-2.5 py-1">
            <button
              type="button"
              class="flex h-7 w-7 items-center justify-center rounded-full border border-line {!form.color ? 'ring-2 ring-fg' : ''}"
              onclick={() => (form.color = undefined)}
              title="No colour"
              aria-label="No colour"
            >
              {#if !form.color}<X size={12} class="text-fg-muted" />{/if}
            </button>
            {#each colors as c (c)}
              <button
                type="button"
                class="h-7 w-7 rounded-full ring-offset-2 ring-offset-panel {form.color === c ? 'ring-2 ring-fg' : ''}"
                style:background={c}
                onclick={() => (form.color = c)}
                aria-label="Colour {c}"
              ></button>
            {/each}
            <input
              type="color"
              class="h-7 w-7 shrink-0 cursor-pointer rounded-full border border-line bg-base p-0"
              value={form.color ?? "#7b61ff"}
              oninput={(e) => (form.color = e.currentTarget.value)}
              aria-label="Custom colour"
              title="Custom colour"
            />
          </div>
        </div>
        <div class="col-span-2">
          <label class="label" for="h-notes">Notes</label>
          <textarea id="h-notes" class="input" rows="2" bind:value={form.notes}></textarea>
        </div>
        <div class="col-span-2">
          <label class="label" for="h-custom">Custom fields <span class="font-normal text-fg-muted">(one <code>key=value</code> per line)</span></label>
          <textarea id="h-custom" class="input font-mono text-xs" rows="2" bind:value={customFields} placeholder="owner=platform-team" spellcheck="false"></textarea>
        </div>
      </div>
      {/if}

      {#if activeTab === "automation"}
      <div class="space-y-4">
        <div>
          <label class="label" for="h-completion">Smart completion on this host</label>
          <select id="h-completion" class="input" value={form.completion ?? ""} onchange={(e) => (form.completion = hostMode(e.currentTarget.value))}>
            <option value="">Follow the settings{envChoice === "production" ? " (production: history only)" : ""}</option>
            <option value="on">Always on</option>
            <option value="history">History only</option>
            <option value="off">Off</option>
          </select>
          <p class="mt-1 text-xs text-fg-muted">
            Suggestions while you type at a prompt. "History only" skips snippets, command options and file names from the host. Nothing happens
            here while Smart completion is off in Settings.
          </p>
        </div>
        <div>
          <label class="label" for="h-startup">Run after connecting</label>
          <input
            id="h-startup"
            class="input font-mono text-xs"
            bind:value={form.startup_command}
            placeholder="sudo -i, cd /srv/app, tmux attach"
            spellcheck="false"
          />
        </div>
        <div data-testid="host-auto-tmux" class="rounded-lg border border-line p-3">
          <label class="flex items-center gap-2 text-sm font-medium">
            <input
              type="checkbox"
              checked={!!form.auto_tmux?.enabled}
              onchange={(e) => (form.auto_tmux = { behavior: "create_if_missing", session: "", mouse: false, ...(form.auto_tmux ?? {}), enabled: e.currentTarget.checked })}
            />
            Auto tmux
          </label>
          <p class="mt-1 text-xs text-fg-muted">When a terminal opens on this host, attach to a tmux session instead of leaving you in the plain shell. Off by default. Nothing is changed on the host, and if tmux is not installed you keep the normal shell.</p>
          {#if form.auto_tmux?.enabled}
            <div class="mt-3 grid grid-cols-2 gap-3">
              <div class="col-span-2">
                <label class="label" for="h-autotmux-behavior">Behavior</label>
                <select id="h-autotmux-behavior" class="input text-sm" value={form.auto_tmux.behavior} onchange={(e) => form.auto_tmux && (form.auto_tmux.behavior = e.currentTarget.value as "attach_existing" | "create_if_missing" | "always_new")}>
                  <option value="create_if_missing">Attach to the session, and create it if it is missing</option>
                  <option value="attach_existing">Attach to the session only if it already exists</option>
                  <option value="always_new">Always start a new session</option>
                </select>
              </div>
              <div>
                <label class="label" for="h-autotmux-session">Preferred session</label>
                <input id="h-autotmux-session" class="input font-mono text-xs" placeholder="main" disabled={form.auto_tmux.behavior === "always_new"} bind:value={form.auto_tmux.session} spellcheck="false" />
              </div>
              <div>
                <label class="label" for="h-autotmux-socket">tmux socket (optional)</label>
                <input id="h-autotmux-socket" class="input font-mono text-xs" placeholder="default" bind:value={form.auto_tmux.socket} spellcheck="false" />
              </div>
              <label class="col-span-2 flex items-center gap-2 text-sm"><input type="checkbox" checked={!!form.auto_tmux.mouse} onchange={(e) => form.auto_tmux && (form.auto_tmux.mouse = e.currentTarget.checked)} /> Turn on tmux mouse support for that session</label>
              <p class="col-span-2 -mt-1 text-xs text-fg-muted">Mouse support is set on that session only; tmux key bindings and its config file are never changed. With it on, hold Shift to select text. A shell that is already inside tmux is left alone, so tmux is never nested.</p>
            </div>
          {/if}
        </div>
        <div data-testid="host-expect">
          <span class="label">Then wait for this, and send that</span>
          {#each form.expect ?? [] as step, i (i)}
            <div class="mb-1 grid grid-cols-[1fr_1fr_4.5rem_auto] items-center gap-1.5">
              <input class="input font-mono text-xs" bind:value={step.wait} placeholder="wait for… (Select a host:)" aria-label="Wait for, step {i + 1}" spellcheck="false" autocomplete="off" />
              <input class="input font-mono text-xs" bind:value={step.send} placeholder="then send… (2)" aria-label="Send, step {i + 1}" spellcheck="false" autocomplete="off" />
              <input class="input text-xs" type="number" min="1" max={EXPECT_MAX_TIMEOUT} bind:value={step.timeout_secs} placeholder="30 s" aria-label="Seconds to wait, step {i + 1}" />
              <button type="button" class="icon-btn h-7 w-7" aria-label="Remove step {i + 1}" onclick={() => (form.expect = (form.expect ?? []).filter((_, j) => j !== i))}><X size={13} /></button>
            </div>
          {/each}
          <button type="button" class="btn-ghost py-1 text-xs" onclick={() => (form.expect = [...(form.expect ?? []), { wait: "", send: "" }])}>Add a step</button>
          <p class="mt-1 text-xs text-fg-muted">For a banner, a menu or a jump box. Each step waits for its text in the output, sends yours and Enter, and gives up after its time. This is stored as plain text, so it can't wait for or send a password or code: type those yourself, or use a key.</p>
        </div>
        <div data-testid="host-hooks" class="space-y-2">
          <span class="label">Commands on this computer</span>
          <div>
            <label class="mb-0.5 block text-xs text-fg-muted" for="h-hook-before">Before connecting</label>
            <input id="h-hook-before" class="input font-mono text-xs" bind:value={form.hook_before} placeholder="vpn up office" spellcheck="false" autocomplete="off" />
          </div>
          <div>
            <label class="mb-0.5 block text-xs text-fg-muted" for="h-hook-after">After the tab closes</label>
            <input id="h-hook-after" class="input font-mono text-xs" bind:value={form.hook_after} placeholder="vpn down office" spellcheck="false" autocomplete="off" />
          </div>
          <p class="text-xs text-fg-muted">Start a VPN, open a tunnel, update a status page. Opening the host shows the exact command and asks you to approve it. <code>{'{host}'}</code>, <code>{'{user}'}</code> and <code>{'{id}'}</code> are filled in when they are safe on a command line. A failing before-command asks whether to connect anyway.</p>
        </div>
        <div data-testid="host-wol">
          <span class="label">Wake-on-LAN</span>
          <div class="grid grid-cols-2 gap-2">
            <div>
              <label class="mb-0.5 block text-xs text-fg-muted" for="h-wol-mac">MAC address</label>
              <input id="h-wol-mac" class="input font-mono text-xs" bind:value={form.wol_mac} placeholder="00:1A:2B:3C:4D:5E" spellcheck="false" autocomplete="off" aria-invalid={form.wol_mac?.trim() && !normalizeMac(form.wol_mac) ? "true" : undefined} />
            </div>
            <div>
              <label class="mb-0.5 block text-xs text-fg-muted" for="h-wol-bc">Broadcast address <span class="font-normal">(optional)</span></label>
              <input id="h-wol-bc" class="input font-mono text-xs" bind:value={form.wol_broadcast} placeholder="whole local network" spellcheck="false" autocomplete="off" aria-invalid={validBroadcast(form.wol_broadcast ?? "") ? undefined : "true"} />
            </div>
          </div>
          <div class="mt-1 flex items-center gap-3 text-xs text-fg-muted">
            <button type="button" class="btn-ghost py-1 text-xs" disabled={!form.wol_mac || !normalizeMac(form.wol_mac) || !validBroadcast(form.wol_broadcast ?? "")} onclick={sendWake}>Send a wake-up now</button>
            {#if wakeNote}<span role="status">{wakeNote}</span>{/if}
          </div>
          <p class="mt-1 text-xs text-fg-muted">Wakes a machine on this computer's network when its connection fails (a button appears next to Reconnect). The machine must be set up to wake, and it has to be on the same network as this computer.</p>
        </div>
        <div data-testid="host-profile">
          <span class="label">Terminal look on this host</span>
          <div class="grid grid-cols-3 gap-2">
            <div>
              <label class="mb-0.5 block text-xs text-fg-muted" for="h-prof-theme">Theme</label>
              <select id="h-prof-theme" class="input" bind:value={profTheme}>
                <option value="">Same as settings</option>
                {#each allThemes(settings.prefs.customThemes) as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
              </select>
            </div>
            <div>
              <label class="mb-0.5 block text-xs text-fg-muted" for="h-prof-size">Text size</label>
              <input id="h-prof-size" class="input" type="number" min={FONT_MIN} max={FONT_MAX} placeholder="Same" bind:value={profSize} />
            </div>
            <div>
              <label class="mb-0.5 block text-xs text-fg-muted" for="h-prof-scroll">Scrollback lines</label>
              <input id="h-prof-scroll" class="input" type="number" min={SCROLLBACK_MIN} max={SCROLLBACK_MAX} step="500" placeholder="Same" bind:value={profScroll} />
            </div>
          </div>
          <p class="mt-1 text-xs text-fg-muted">Handy for telling hosts apart at a glance, such as a different colour for production. Empty fields follow Settings.</p>
        </div>
        <div>
          <span class="label">Tunnels that start when the vault unlocks</span>
          {#if !id}
            <p class="text-xs text-fg-muted">Save the host first to add tunnels for it, under <strong>Tunnels</strong>.</p>
          {:else if hostForwards.length === 0}
            <p class="text-xs text-fg-muted">No tunnels for this host yet. Add one under <strong>Tunnels</strong>.</p>
          {:else}
            <div class="space-y-1">
              {#each hostForwards as f (f.id)}
                <label class="flex items-center gap-2 rounded-md border border-line px-2.5 py-1.5 text-sm">
                  <input type="checkbox" class="accent-input" checked={!!f.data?.auto_start} onchange={() => toggleAutoStart(f)} />
                  <span class="min-w-0 flex-1 truncate">{f.data?.label}</span>
                </label>
              {/each}
            </div>
          {/if}
        </div>
      </div>
      {/if}
    </form>
  {/if}
  {#snippet footer()}
    {#if generatedKey}
      <button class="btn-secondary" onclick={copyKey}>
        {#if copied}<Check size={14} /> Copied{:else}<Copy size={14} /> Copy public key{/if}
      </button>
      <button class="btn-primary" onclick={() => (ui.modal = null)}>Done</button>
    {:else}
      <button class="btn-ghost" type="button" onclick={() => (ui.modal = null)}>Cancel</button>
      <button class="btn-primary" type="submit" form="host-form" disabled={busy}>{busy ? "Saving…" : "Save"}</button>
    {/if}
  {/snippet}
</Modal>
