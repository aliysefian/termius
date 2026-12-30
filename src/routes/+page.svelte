<script lang="ts">
  import { onMount } from "svelte";
  import { Copy, KeyRound, X } from "lucide-svelte";
  import Spinner from "$lib/components/Spinner.svelte";
  import { writeText } from "@tauri-apps/plugin-clipboard-manager";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import * as api from "$lib/api";
  import { closeAction, exitAction } from "$lib/closebehavior";
  import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
  import ActivityBar from "$lib/components/ActivityBar.svelte";
  import CreateTunnelDialog from "$lib/components/tunnels/CreateTunnelDialog.svelte";
  import IntelligenceView from "$lib/components/intelligence/IntelligenceView.svelte";
  import ToolsView from "$lib/components/tools/ToolsView.svelte";
  import SftpView from "$lib/components/SftpView.svelte";
  import HostForm from "$lib/components/HostForm.svelte";
  import HostTree from "$lib/components/HostTree.svelte";
  import TopBar from "$lib/components/TopBar.svelte";
  import RightDock from "$lib/components/RightDock.svelte";
  import BottomDock from "$lib/components/BottomDock.svelte";
  import { bottomFits, rightFits } from "$lib/docklayout";
  import { effectiveWidth } from "$lib/sidebarsize";
  import ResizablePanel from "$lib/components/ResizablePanel.svelte";
  import IdentityForm from "$lib/components/IdentityForm.svelte";
  import KeychainPanel from "$lib/components/KeychainPanel.svelte";
  import KeysPanel from "$lib/components/KeysPanel.svelte";
  import GroupsPanel from "$lib/components/GroupsPanel.svelte";
  import KnownHostsPanel from "$lib/components/KnownHostsPanel.svelte";
  import VaultPanel from "$lib/components/VaultPanel.svelte";
  import SecurityReview from "$lib/components/SecurityReview.svelte";
  import FleetPanel from "$lib/components/FleetPanel.svelte";
  import FleetView from "$lib/components/FleetView.svelte";
  import TopologyView from "$lib/components/TopologyView.svelte";
  import InfrastructureView from "$lib/components/infra/InfrastructureView.svelte";
  import OpsView from "$lib/components/OpsView.svelte";
  import TmuxMonitor from "$lib/components/tmux/TmuxMonitor.svelte";
  import MonitoringView from "$lib/components/MonitoringView.svelte";
  import DbExportDialog from "$lib/components/databases/ExportDialog.svelte";
  import DbImportDialog from "$lib/components/databases/ImportDialog.svelte";
  import MonitorTargetForm from "$lib/components/MonitorTargetForm.svelte";
  import AlertRuleForm from "$lib/components/AlertRuleForm.svelte";
  import PortScanDialog from "$lib/components/PortScanDialog.svelte";
  // The monitoring page's data follows the vault in the background, and counts new alerts for the rail.
  import "$lib/stores/monitoring.svelte";
  import { startScheduler } from "$lib/stores/scheduler.svelte";
  import { fim } from "$lib/stores/fim.svelte";
  import { terminals } from "$lib/detach";
  import RunbooksView from "$lib/components/RunbooksView.svelte";
  import KubernetesView from "$lib/components/KubernetesView.svelte";
  // Alerts run in the background whichever page is open.
  import "$lib/stores/alerts.svelte";
  import DatabasesView from "$lib/components/DatabasesView.svelte";
  import ContainersView from "$lib/components/ContainersView.svelte";
  import DashboardView from "$lib/components/DashboardView.svelte";
  import HostMonitor from "$lib/components/HostMonitor.svelte";
  import HostMetricsModal from "$lib/components/hostmetrics/HostMetricsModal.svelte";
  import ContainerPull from "$lib/components/ContainerPull.svelte";
  import ContainerPrune from "$lib/components/ContainerPrune.svelte";
  import DbConnectionForm from "$lib/components/DbConnectionForm.svelte";
  import ChangelogView from "$lib/components/ChangelogView.svelte";
  import HostKeyDialog from "$lib/components/HostKeyDialog.svelte";
  import AgentPromptDialog from "$lib/components/AgentPromptDialog.svelte";
  import CliPromptDialog from "$lib/components/CliPromptDialog.svelte";
  import UpdateBanner from "$lib/components/UpdateBanner.svelte";
  import { updates } from "$lib/stores/updates.svelte";
  import RecoveryKeyDialog from "$lib/components/RecoveryKeyDialog.svelte";
  import SaveWorkspace from "$lib/components/SaveWorkspace.svelte";
  import ShortcutsDialog from "$lib/components/ShortcutsDialog.svelte";
  import ConfigHistoryDrawer from "$lib/components/ConfigHistoryDrawer.svelte";
  import BulkEditForm from "$lib/components/BulkEditForm.svelte";
  import ServerDialog from "$lib/components/ServerDialog.svelte";
  import SerialDialog from "$lib/components/SerialDialog.svelte";
  import HostDetails from "$lib/components/HostDetails.svelte";
  import SettingsPanel from "$lib/components/SettingsPanel.svelte";
  import SnippetForm from "$lib/components/SnippetForm.svelte";
  import SnippetsPanel from "$lib/components/SnippetsPanel.svelte";
  import Onboarding from "$lib/components/Onboarding.svelte";
  import Tour from "$lib/components/Tour.svelte";
  import DiagnoseDrawer from "$lib/components/DiagnoseDrawer.svelte";
  import SnippetPack from "$lib/components/SnippetPack.svelte";
  import ImportInventory from "$lib/components/ImportInventory.svelte";
  import HostsTransfer from "$lib/components/HostsTransfer.svelte";
  import TerminalSearch from "$lib/components/TerminalSearch.svelte";
  import IntegrationInstall from "$lib/components/IntegrationInstall.svelte";
  import StatusBar from "$lib/components/StatusBar.svelte";
  import TerminalArea from "$lib/components/TerminalArea.svelte";
  import UnlockScreen from "$lib/components/UnlockScreen.svelte";
  import CommandPalette from "$lib/components/CommandPalette.svelte";
  import ImportSshConfig from "$lib/components/ImportSshConfig.svelte";
  import QuickConnect from "$lib/components/QuickConnect.svelte";
  import MasterPasswordPrompt from "$lib/components/MasterPasswordPrompt.svelte";
  import { secrets } from "$lib/secrets.svelte";
  import RunOnHosts from "$lib/components/RunOnHosts.svelte";
  import SnippetVarsDialog from "$lib/components/SnippetVarsDialog.svelte";
  import { handleShortcut } from "$lib/shortcuts";
  import { settings } from "$lib/stores/settings.svelte";
  import { PAGE_VIEWS, paneLabel, ui } from "$lib/stores/ui.svelte";
  import { vaultStore } from "$lib/stores/vault.svelte";
  import { networkStore } from "$lib/stores/network.svelte";

  let ready = $state(false);
  let windowWidth = $state(typeof window === "undefined" ? 1600 : window.innerWidth);
  let windowHeight = $state(typeof window === "undefined" ? 900 : window.innerHeight);
  /** The docks belong to the terminals; pages and the file browser use the whole area. */
  const LIST_VIEWS = ["hosts", "favorites", "fleetlist", "keychain", "snippets"];
  /** Width the list panel takes now, so the right dock leaves the terminal its room. */
  const leftUsed = $derived(!settings.prefs.sidebarHidden && !settings.prefs.focusMode && LIST_VIEWS.includes(ui.view) ? effectiveWidth(settings.prefs.sidebarWidth, windowWidth) : 0);
  const terminalView = $derived(!PAGE_VIEWS.includes(ui.view) && ui.view !== "sftp");

  /** The name of the page being shown, for screen readers (pages that draw their own heading say it twice, which is harmless). */
  const VIEW_TITLES: Record<string, string> = {
    hosts: "Hosts", favorites: "Favorite hosts", fleetlist: "Fleet", keychain: "Credentials", snippets: "Snippets", forwarding: "Tunnels, network diagnostics and local services", sftp: "Files", databases: "Databases",
    containers: "Containers", kubernetes: "Kubernetes", ops: "Operations", tmux: "Tmux", monitoring: "Monitoring", runbooks: "Runbooks", fleet: "Fleet", settings: "Settings", keys: "Keys", groups: "Groups and proxies",
    knownhosts: "Known hosts", vault: "Vault", "security-review": "Security review", changelog: "Changelog", intelligence: "Infrastructure Intelligence",
  };

  // -- keyboard shortcuts (capture phase: beat xterm to the key) ---------
  onMount(() => startScheduler());
  // File Integrity scans what is due while the app is open and unlocked (see stores/fim.svelte.ts).
  onMount(() => fim.start());

  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (handleShortcut(e)) {
        e.preventDefault();
        e.stopPropagation();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  });

  // -- window title follows the active pane --------------------------------
  const windowTitle = $derived.by(() => {
    const tab = ui.activeTab;
    const pane = tab?.panes.find((p) => p.id === tab.activePaneId) ?? tab?.panes[0];
    if (!tab || !pane) return "SSHVault";
    return `${tab.customTitle ?? paneLabel(pane.target).split(" · ")[0]} · SSHVault`;
  });
  $effect(() => {
    void getCurrentWindow().setTitle(windowTitle).catch(() => {});
  });

  // -- closing the window: into the tray, or quit (asking first with live sessions) --
  /** Tell the person once that a closed window is still running, and where to find it. */
  async function trayNotice() {
    if (settings.prefs.trayNoticeShown) return;
    settings.prefs.trayNoticeShown = true;
    try {
      let ok = await isPermissionGranted();
      if (!ok) ok = (await requestPermission()) === "granted";
      if (ok) sendNotification({ title: "SSHVault is still running", body: "Sessions and tunnels stay open. Use the tray icon to open the window again, or its Exit to quit." });
    } catch {
      // No notification service: the tray icon is there all the same.
    }
  }

  // A terminal moved to or from another window: take it in, or let it go, without touching its session.
  onMount(() => {
    const off = [
      terminals.onIncoming((i) => i.info && ui.adoptPane(i.info.pane, i.info.title)),
      terminals.onMoved((e) => ui.releasePane(e.pane_id)),
      terminals.onMoveFailed((e) => ui.notify("error", `The terminal could not be moved: ${e.reason}`)),
    ];
    // Announced before this listener existed (a detached window closed while the app was starting).
    void terminals.incoming().then((l) => l.forEach((i) => i.info && ui.adoptPane(i.info.pane, i.info.title))).catch(() => {});
    return () => off.forEach((p) => void p.then((f) => f()));
  });

  onMount(() => {
    let closing = false;
    let trayAvailable = false;
    const win = getCurrentWindow();
    void api.appWindow.trayAvailable().then((ok) => (trayAvailable = ok)).catch(() => {});
    const un = win.onCloseRequested(async (e) => {
      if (closing) return;
      // Save what was open so it can come back next time, unless the vault
      // was already locked (then there's nothing open worth saving over).
      if (vaultStore.unlocked) settings.saveLastSession(ui.snapshotWorkspace());
      const live = ui.liveSessions(ui.tabs);
      // Terminals in detached windows are sessions too: closing here must not end them without saying so.
      live.connected += await terminals.detachedCount().catch(() => 0);
      const context = { closeToTray: settings.prefs.closeToTray, trayAvailable, connected: live.connected, confirmSessions: settings.prefs.confirmCloseSessions };
      let action = closeAction(context);
      if (action === "close") return;
      e.preventDefault();
      if (action === "hide") {
        try {
          await api.appWindow.hideToTray();
          void trayNotice();
          return;
        } catch {
          // The tray went away after all: close the way it works without one.
          trayAvailable = false;
          action = closeAction({ ...context, trayAvailable });
        }
      }
      if (action === "close" || (await ui.confirmClose(live, "SSHVault"))) {
        closing = true;
        await win.destroy();
      }
    });
    // Exit in the tray. Answer at once (unanswered, the app quits on its own after a few seconds, so a stuck window
    // can't stop Exit), keep the open tabs for next time, ask if live sessions would end, then quit for real.
    const unExit = api.appWindow.onExitRequested(async () => {
      await api.appWindow.exitAck().catch(() => false);
      if (vaultStore.unlocked) settings.saveLastSession(ui.snapshotWorkspace());
      const live = ui.liveSessions(ui.tabs);
      live.connected += await terminals.detachedCount().catch(() => 0);
      if (exitAction({ connected: live.connected, confirmSessions: settings.prefs.confirmCloseSessions }) === "confirm") {
        await api.appWindow.show().catch(() => {});
        if (!(await ui.confirmClose(live, "SSHVault"))) return;
      }
      closing = true;
      await api.appWindow.exit();
    });
    return () => {
      void un.then((f) => f());
      void unExit.then((f) => f());
    };
  });

  // -- auto-lock after inactivity -----------------------------------------
  let lastActivity = Date.now();
  let lastReport = 0;
  /** Tell the backend someone is here, so it can lock an idle vault even if this window's timer never fires. */
  function report() {
    lastReport = Date.now();
    if (vaultStore.unlocked) void api.vault.activity(settings.prefs.autoLockMinutes || 0).catch(() => {});
  }
  onMount(() => {
    const bump = () => {
      lastActivity = Date.now();
      if (Date.now() - lastReport > 10_000) report();
    };
    const events = ["keydown", "mousedown", "mousemove", "wheel", "touchstart"] as const;
    for (const ev of events) window.addEventListener(ev, bump, { capture: true, passive: true });
    const timer = setInterval(() => {
      const minutes = settings.prefs.autoLockMinutes;
      if (!minutes || !vaultStore.unlocked) return;
      if (Date.now() - lastActivity >= minutes * 60_000) {
        void vaultStore.lock().then(() => ui.notify("info", "Vault locked after inactivity."));
      }
    }, 15_000);
    return () => {
      clearInterval(timer);
      for (const ev of events) window.removeEventListener(ev, bump, { capture: true });
    };
  });
  // If the app closed by itself last time, say so once, and where to read why.
  onMount(() => {
    void api.crash.log().then((c) => {
      const last = c?.entries?.[0];
      if (!last || last.at <= settings.prefs.crashSeenAt) return;
      settings.prefs.crashSeenAt = last.at;
      ui.notify("error", `SSHVault closed unexpectedly on ${new Date(last.at * 1000).toLocaleString()}. The reason is in Settings → Advanced → Diagnostics.`);
    }).catch(() => {});
  });
  // The backend locked an idle vault itself: show the lock screen.
  onMount(() => {
    const un = api.vault.onIdleLocked(() => {
      void vaultStore.refreshStatus();
      ui.notify("info", "Vault locked after inactivity.");
    });
    return () => void un.then((f) => f());
  });
  // Unlocking counts as activity; locking abandons any pending reveal.
  $effect(() => {
    if (vaultStore.unlocked) {
      lastActivity = Date.now();
      void settings.prefs.autoLockMinutes;
      report();
    } else secrets.cancel();
  });
  $effect(() => {
    if (ui.view === "sftp") ui.sftpVisited = true;
  });
  onMount(async () => {
    await vaultStore.init();
    void networkStore.init();
    ready = true;
    // After start-up settles, so it never slows the first screen.
    setTimeout(() => void updates.init(), 3000);
  });

  /** Once, after an update actually took effect (the running version changed since last launch), points at the changelog. */
  async function announceIfUpdated() {
    await updates.loadInfo();
    const current = updates.info?.version;
    if (!current) return;
    const last = settings.prefs.lastSeenVersion;
    if (last && last !== current) {
      ui.notify("info", `Updated to v${current}.`, { label: "View changelog", run: () => (ui.view = "changelog") }, 10000);
    }
    settings.prefs.lastSeenVersion = current;
  }

  // Wait until the vault is actually unlocked (and so the toast is visible
  // and its countdown means something) before checking, and only once per
  // run of the app.
  let announced = false;
  $effect(() => {
    if (vaultStore.unlocked && !announced) {
      announced = true;
      void announceIfUpdated();
    }
  });
</script>

<svelte:window bind:innerWidth={windowWidth} bind:innerHeight={windowHeight} />

{#if !ready}
  <main class="flex h-screen items-center justify-center" aria-label="SSHVault"><Spinner label="Starting…" /></main>
{:else if !vaultStore.unlocked}
  <UnlockScreen />
{:else}
  <div class="flex h-screen flex-col overflow-hidden {settings.prefs.density === 'compact' ? 'density-compact' : ''} {settings.prefs.focusMode ? 'focus-mode' : ''}">
    {#if settings.prefs.focusMode}
      <button
        class="fixed right-2 top-1 z-40 rounded-md border border-line bg-panel/80 px-2 py-0.5 text-[11px] text-fg-muted opacity-40 hover:opacity-100"
        onclick={() => (settings.prefs.focusMode = false)}
        title="Leave focus mode (Ctrl+Shift+U)">Exit focus</button
      >
    {/if}
    {#if !settings.prefs.focusMode}
      <TopBar {windowWidth} {windowHeight} {leftUsed} />
    {/if}
    <div class="flex min-h-0 flex-1 overflow-hidden">
    <!-- Shell focus also puts the rail away: the toolbar stays, and its focus button is the way back. -->
    {#if !settings.prefs.focusMode && !settings.prefs.shellFocus}
      <ActivityBar />
    {/if}

    {#if !settings.prefs.sidebarHidden && !settings.prefs.focusMode && LIST_VIEWS.includes(ui.view)}
      <ResizablePanel>
        {#if ui.view === "hosts"}
          <HostTree />
        {:else if ui.view === "favorites"}
          <HostTree favoritesOnly />
        {:else if ui.view === "fleetlist"}
          <FleetPanel />
        {:else if ui.view === "keychain"}
          <KeychainPanel />
        {:else if ui.view === "snippets"}
          <SnippetsPanel />
        {/if}
      </ResizablePanel>
    {/if}

    <!-- Terminals and SFTP stay mounted while hidden so their sessions survive view switches. -->
    <main class="flex min-w-0 flex-1 flex-col {terminalView && !settings.prefs.focusMode ? 'workbench p-1.5' : ''}" aria-label="SSHVault">
    <h1 class="sr-only">{VIEW_TITLES[ui.view] ?? "SSHVault"}</h1>
    <div class="flex min-h-0 min-w-0 flex-1">
    <div class="flex min-h-0 min-w-0 flex-1">
    <div class="min-w-0 flex-1 {PAGE_VIEWS.includes(ui.view) || ui.view === 'sftp' ? 'hidden' : 'flex'}">
      <TerminalArea />
    </div>
    {#if ui.sftpVisited}
      <div class="min-w-0 flex-1 {ui.view === 'sftp' ? 'flex' : 'hidden'}">
        <SftpView />
      </div>
    {/if}
    {#if ui.view === "dashboard"}
      <DashboardView />
    {:else if ui.view === "forwarding"}
      <ToolsView />
    {:else if ui.view === "settings"}
      <SettingsPanel />
    {:else if ui.view === "keys"}
      <KeysPanel />
    {:else if ui.view === "groups"}
      <GroupsPanel />
    {:else if ui.view === "knownhosts"}
      <KnownHostsPanel />
    {:else if ui.view === "vault"}
      <VaultPanel />
    {:else if ui.view === "security-review"}
      <SecurityReview />
    {:else if ui.view === "fleet"}
      <FleetView />
    {:else if ui.view === "infra"}
      <InfrastructureView />
    {:else if ui.view === "intelligence"}
      <IntelligenceView />
    {:else if ui.view === "topology"}
      <TopologyView />
    {:else if ui.view === "runbooks"}
      <RunbooksView />
    {:else if ui.view === "ops"}
      <OpsView />
    {:else if ui.view === "tmux"}
      <TmuxMonitor />
    {:else if ui.view === "monitoring"}
      <MonitoringView />
    {:else if ui.view === "kubernetes"}
      <KubernetesView />
    {:else if ui.view === "databases"}
      <DatabasesView />
    {:else if ui.view === "containers"}
      <ContainersView />
    {:else if ui.view === "changelog"}
      <ChangelogView />
    {/if}
    </div>
    {#if terminalView && !settings.prefs.focusMode && rightFits(windowWidth, leftUsed)}
      <RightDock {windowWidth} {leftUsed} />
    {/if}
    </div>
    {#if terminalView && !settings.prefs.focusMode && bottomFits(windowHeight)}
      <BottomDock {windowHeight} />
    {/if}
    </main>
    </div>
    <StatusBar />
  </div>

  {#if ui.modal?.kind === "host"}
    {#key ui.modal.id}
      <HostForm id={ui.modal.id} group={ui.modal.group} />
    {/key}
  {:else if ui.modal?.kind === "identity"}
    {#key ui.modal.id}
      <IdentityForm id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "snippet"}
    {#key ui.modal.id}
      <SnippetForm id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "forward"}
    {#key ui.modal.id}
      <CreateTunnelDialog id={ui.modal.id} template={ui.modal.template} />
    {/key}
  {:else if ui.modal?.kind === "monitor-target"}
    {#key ui.modal.id}
      <MonitorTargetForm id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "port-scan"}
    {#key ui.modal.id}
      <PortScanDialog id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "alert-rule"}
    {#key ui.modal.id}
      <AlertRuleForm id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "db-connection"}
    {#key ui.modal.id}
      <DbConnectionForm id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "db-export"}
    {#key ui.modal.table}
      <DbExportDialog connId={ui.modal.connId} database={ui.modal.database} table={ui.modal.table} />
    {/key}
  {:else if ui.modal?.kind === "db-import"}
    {#key ui.modal.table}
      <DbImportDialog connId={ui.modal.connId} database={ui.modal.database} table={ui.modal.table} />
    {/key}
  {:else if ui.modal?.kind === "host-metrics"}
    {#key ui.modal.id}
      <HostMetricsModal id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "host-monitor"}
    {#key ui.modal.id}
      <HostMonitor id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "container-pull"}
    <ContainerPull sourceKey={ui.modal.sourceKey} />
  {:else if ui.modal?.kind === "container-prune"}
    {#key ui.modal.what}
      <ContainerPrune sourceKey={ui.modal.sourceKey} what={ui.modal.what} />
    {/key}
  {:else if ui.modal?.kind === "quick-connect"}
    <QuickConnect initial={ui.modal.initial} />
  {:else if ui.modal?.kind === "import-ssh-config"}
    <ImportSshConfig />
  {:else if ui.modal?.kind === "snippet-vars"}
    <SnippetVarsDialog command={ui.modal.command} names={ui.modal.names} opts={ui.modal.opts} />
  {:else if ui.modal?.kind === "run-on-hosts"}
    <RunOnHosts command={ui.modal.command} />
  {:else if ui.modal?.kind === "save-workspace"}
    <SaveWorkspace />
  {:else if ui.modal?.kind === "shortcuts"}
    <ShortcutsDialog />
  {:else if ui.modal?.kind === "serial"}
    <SerialDialog />
  {:else if ui.modal?.kind === "bulk-edit"}
    <BulkEditForm />
  {:else if ui.modal?.kind === "server-group"}
    {#key `${ui.modal.serverId ?? ""}:${(ui.modal.ids ?? []).join(",")}`}
      <ServerDialog />
    {/key}
  {:else if ui.modal?.kind === "host-details"}
    {#key ui.modal.id}
      <HostDetails id={ui.modal.id} />
    {/key}
  {:else if ui.modal?.kind === "integration-install"}
    {#key ui.modal.hostId}
      <IntegrationInstall hostId={ui.modal.hostId} />
    {/key}
  {:else if ui.modal?.kind === "import-inventory"}
    <ImportInventory />
  {:else if ui.modal?.kind === "hosts-transfer"}
    <HostsTransfer initialTab={ui.modal.tab ?? "export"} />
  {:else if ui.modal?.kind === "terminal-search"}
    <TerminalSearch />
  {:else if ui.modal?.kind === "snippet-pack"}
    <SnippetPack />
  {:else if ui.modal?.kind === "onboarding"}
    <Onboarding />
  {/if}

  {#if ui.configHistory}
    {#key ui.configHistory.hostId + (ui.configHistory.path ?? "")}<ConfigHistoryDrawer />{/key}
  {/if}

  <HostKeyDialog />
  <AgentPromptDialog />
  <CliPromptDialog />
  <UpdateBanner />

  {#if ui.paletteOpen}
    <CommandPalette />
  {/if}

  {#if ui.tour}<Tour />{/if}
  {#if ui.diagnoseHost}<DiagnoseDrawer hostId={ui.diagnoseHost} />{/if}

  <MasterPasswordPrompt />
  <RecoveryKeyDialog />

  {#if ui.toasts.length}
    <div class="pointer-events-none fixed inset-x-0 bottom-4 z-50 flex flex-col items-center gap-2 px-4">
      {#each ui.toasts as toast (toast.id)}
        <div
          class="anim-pop pointer-events-auto flex w-full max-w-md items-start gap-3 rounded-md border px-4 py-2 text-sm shadow-xl
            {toast.kind === 'error' ? 'border-danger/30 bg-panel text-danger' : toast.kind === 'warning' ? 'border-warning/40 bg-warning/10 text-warning' : 'border-line bg-panel text-fg'}"
          role={toast.kind === "error" ? "alert" : "status"}
        >
          {#if toast.kind === "warning"}<KeyRound size={15} class="mt-0.5 shrink-0" aria-hidden="true" />{/if}
          <span class="line-clamp-3 min-w-0 flex-1 break-words">{toast.text}</span>
          {#if toast.action}
            <button class="shrink-0 font-semibold text-accent hover:underline" onclick={() => ui.runToastAction(toast.id)}>{toast.action.label}</button>
          {/if}
          {#if toast.kind === "error" && toast.text.length > 120}
            <button class="shrink-0 text-fg-muted hover:text-fg" title="Copy the full message" aria-label="Copy the full message" onclick={() => void writeText(toast.text).catch(() => {})}><Copy size={14} /></button>
          {/if}
          <button class="-mr-1 shrink-0 text-fg-muted hover:text-fg" aria-label="Dismiss" onclick={() => ui.dismissToast(toast.id)}><X size={14} /></button>
        </div>
      {/each}
    </div>
  {/if}

  {#if vaultStore.error}
    <div class="fixed bottom-4 right-4 flex max-w-sm items-start gap-3 rounded-md border border-danger/30 bg-panel px-4 py-3 text-sm text-danger shadow-xl" role="alert">
      <span class="min-w-0 flex-1 break-words">{vaultStore.error}</span>
      <button class="-mr-1 shrink-0 text-fg-muted hover:text-fg" aria-label="Dismiss" onclick={() => (vaultStore.error = null)}><X size={14} /></button>
    </div>
  {/if}
{/if}
