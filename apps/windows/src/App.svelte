<script>
  import { onMount } from "svelte";
  import { check } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { api, linkText } from "./lib/api.js";
  import Icon from "./lib/Icon.svelte";
  import Home from "./lib/Home.svelte";
  import History from "./lib/History.svelte";
  import Settings from "./lib/Settings.svelte";
  import Pair from "./lib/Pair.svelte";

  let view = $state(null);
  let page = $state("home");
  let toast = $state(null);
  let toastTimer;

  const peer = $derived(view?.peers?.find((p) => p.state === "connected") ?? view?.peers?.at(-1));

  async function refresh() {
    view = await api.state();
    if (view && view.peers.length === 0 && page !== "settings") page = "pair";
  }

  // Updates: checked each time the window opens (never in the background).
  let update = $state(null);
  let installing = $state(false);

  async function checkUpdates(manual = false) {
    if (!view?.updates) return "";
    try {
      update = await check();
      return update ? `Version ${update.version} is available.` : "You have the latest version.";
    } catch (e) {
      return manual ? "Couldn't check for updates. Try again later." : "";
    }
  }

  async function installUpdate() {
    installing = true;
    try {
      await update.downloadAndInstall();
      await relaunch();
    } catch (e) {
      installing = false;
      say("The update didn't install: " + e, true);
    }
  }

  function say(text, bad = false) {
    toast = { text, bad };
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => (toast = null), 3200);
  }

  onMount(() => {
    refresh().then(() => checkUpdates());
    const offs = [
      api.on("changed", refresh),
      api.on("transfer", refresh),
      api.on("paired", (e) => {
        say(`Paired with ${e.payload}`);
        page = "home";
        refresh();
      }),
    ];
    return () => offs.forEach((p) => p.then((f) => f()));
  });

  const nav = [
    ["home", "Home", "home"],
    ["history", "History", "history"],
    ["pair", "Pair a phone", "plus"],
    ["settings", "Settings", "settings"],
  ];
</script>

<div class="shell">
  <aside>
    <div class="brand row">
      <svg width="22" height="22" viewBox="0 0 1024 1024" aria-hidden="true">
        <rect x="32" y="32" width="960" height="960" rx="224" fill="var(--accent)" />
        <circle cx="398" cy="512" r="210" fill="none" stroke="#fff" stroke-width="92" />
        <circle cx="626" cy="512" r="210" fill="none" stroke="#fff" stroke-width="92" stroke-opacity=".78" />
      </svg>
      <strong>{view?.app_name ?? "Twyn"}</strong>
    </div>

    {#if peer}
      <div class="device card">
        <div class="row">
          <div class="dev-icon"><Icon name="phone" /></div>
          <div class="grow">
            <div class="ellipsis" style="font-weight:600">{peer.name}</div>
            <div class="state {peer.state}">
              <span class="dot"></span>{linkText(peer)}
            </div>
          </div>
        </div>
        {#if view?.phone_status?.battery_percent != null}
          <div class="row faint small">
            <Icon name="battery" size={15} />
            {view.phone_status.battery_percent}%{view.phone_status.charging ? " · charging" : ""}
          </div>
        {/if}
      </div>
    {/if}

    <nav>
      {#each nav as [id, label, icon]}
        <button class="ghost navbtn" class:active={page === id} onclick={() => (page = id)}>
          <Icon name={icon} />{label}
        </button>
      {/each}
    </nav>
    <div class="grow"></div>
    {#if update}
      <div class="card update">
        <div style="font-weight:600">Update available</div>
        <div class="faint">Version {update.version}</div>
        <button class="primary" disabled={installing} onclick={installUpdate}>{installing ? "Installing…" : "Install and restart"}</button>
      </div>
    {/if}
    <div class="faint small">{view?.me} · v{view?.version}</div>
  </aside>

  <main>
    {#if !view}
      <p class="muted">Starting…</p>
    {:else if page === "pair"}
      <Pair {view} {say} onDone={() => (page = "home")} />
    {:else if page === "home"}
      <Home {view} {peer} {say} {refresh} />
    {:else if page === "history"}
      <History {say} />
    {:else}
      <Settings {view} {say} {refresh} go={(p) => (page = p)} {checkUpdates} />
    {/if}
  </main>

  {#if toast}
    <div class="snack" class:bad={toast.bad} role="status">{toast.text}</div>
  {/if}
</div>

<style>
  .shell { display: flex; height: 100%; }
  aside { width: 248px; flex: none; padding: 16px 12px; display: flex; flex-direction: column; gap: 10px; }
  .brand { padding: 2px 6px 8px; gap: 8px; font-size: 15px; }
  .device { padding: 14px; display: flex; flex-direction: column; gap: 10px; }
  .dev-icon { width: 36px; height: 36px; border-radius: 10px; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; flex: none; }
  .state { font-size: 12px; color: var(--muted); display: flex; align-items: center; gap: 6px; }
  .state .dot { width: 7px; height: 7px; border-radius: 50%; background: var(--faint); }
  .state.connected { color: var(--ok); font-weight: 500; }
  .state.connected .dot { background: var(--ok); }
  .state.connecting .dot { background: var(--warn); animation: pulse 1s infinite alternate; }
  @keyframes pulse { to { opacity: 0.3; } }
  nav { display: flex; flex-direction: column; gap: 2px; }
  .navbtn { justify-content: flex-start; padding: 8px 10px; color: var(--muted); }
  .navbtn.active { background: var(--card); color: var(--text); border-color: var(--line); font-weight: 600; }
  .small { font-size: 12px; padding: 0 6px; }
  .update { padding: 12px 14px; display: flex; flex-direction: column; gap: 6px; font-size: 13px; }
  main { flex: 1; min-width: 0; overflow: auto; padding: 22px 28px 28px; }
  .snack { position: fixed; bottom: 20px; left: 50%; transform: translateX(-50%); background: var(--text); color: var(--bg); padding: 10px 16px; border-radius: 10px; font-size: 13px; box-shadow: 0 6px 24px rgb(0 0 0 / 0.2); }
  .snack.bad { background: var(--bad); color: #fff; }
</style>
