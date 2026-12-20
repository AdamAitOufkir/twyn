<script>
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { check } from "@tauri-apps/plugin-updater";
  import { relaunch } from "@tauri-apps/plugin-process";
  import { api, linkText, wallSrc } from "./lib/api.js";
  import { computeTheme } from "./lib/theme.js";
  import Icon from "./lib/Icon.svelte";
  import Art from "./lib/Art.svelte";
  import Rings from "./lib/Rings.svelte";
  import Home from "./lib/Home.svelte";
  import History from "./lib/History.svelte";
  import Settings from "./lib/Settings.svelte";
  import Pair from "./lib/Pair.svelte";

  let view = $state(null);
  let page = $state("home");
  let toast = $state(null);
  let toastTimer;
  let justPaired = $state(null); // name of the phone that just paired

  const peer = $derived(view?.peers?.find((p) => p.state === "connected") ?? view?.peers?.at(-1));
  const connected = $derived(peer?.state === "connected");
  const ring = $derived(connected ? "linked" : peer?.state === "connecting" ? "waiting" : "apart");

  const theme = $derived(
    computeTheme(view?.settings, view?.wallpapers, wallSrc),
  );
  $effect(() => {
    const root = document.documentElement.style;
    for (const [k, v] of Object.entries(theme.vars)) root.setProperty(k, v);
  });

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

  const win = getCurrentWindow();
  let maximized = $state(false);

  onMount(() => {
    refresh().then(() => checkUpdates());
    win.isMaximized().then((m) => (maximized = m)).catch(() => {});
    const offs = [
      api.on("changed", refresh),
      api.on("transfer", refresh),
      api.on("paired", (e) => {
        if (page === "pair") {
          // Let the rings join before moving on.
          justPaired = e.payload;
          setTimeout(() => {
            justPaired = null;
            if (page === "pair") page = "home";
          }, 1700);
        } else {
          say(`Paired with ${e.payload}`);
        }
        refresh();
      }),
      win.onResized(() => win.isMaximized().then((m) => (maximized = m))),
    ];
    return () => offs.forEach((p) => p.then((f) => f()));
  });

  const nav = [
    ["home", "Home", "home"],
    ["history", "History", "history"],
    ["settings", "Settings", "settings"],
  ];
  const battery = $derived(view?.phone_status?.battery_percent);
</script>

<div class="window" style:background={theme.vars["--root-bg"]}>
  {#if theme.image || theme.art}
    <div class="wall" aria-hidden="true">
      <div class="pic">
        {#if theme.image}
          <img src={theme.image} alt="" />
        {:else}
          <Art kind={theme.art} />
        {/if}
      </div>
      <div class="scrim"></div>
    </div>
  {/if}

  <div class="frame">
    <header class="titlebar" data-tauri-drag-region>
      <div class="grow" data-tauri-drag-region></div>
      <button class="wbtn" aria-label="Minimize" onclick={() => win.minimize()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10" stroke="currentColor" /></svg>
      </button>
      <button class="wbtn" aria-label={maximized ? "Restore" : "Maximize"} onclick={() => win.toggleMaximize()}>
        {#if maximized}
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="2.5" width="7" height="7" rx="1.2" fill="none" stroke="currentColor" /><path d="M2.5 2.5V1.7a1.2 1.2 0 0 1 1.2-1.2h4.6a1.2 1.2 0 0 1 1.2 1.2v4.6a1.2 1.2 0 0 1-1.2 1.2h-.8" fill="none" stroke="currentColor" /></svg>
        {:else}
          <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="0.5" width="9" height="9" rx="1.5" fill="none" stroke="currentColor" /></svg>
        {/if}
      </button>
      <button class="wbtn close" aria-label="Close" onclick={() => win.close()}>
        <svg width="10" height="10" viewBox="0 0 10 10" aria-hidden="true"><path d="M0 0l10 10M10 0 0 10" stroke="currentColor" /></svg>
      </button>
    </header>

    <div class="body">
      <aside>
        <div class="brand">
          <svg width="31" height="20" viewBox="9.25 3.25 45.5 29.5" aria-hidden="true"><circle cx="24" cy="18" r="13" fill="none" stroke="var(--accent)" stroke-width="3.5" /><circle cx="40" cy="18" r="13" fill="none" stroke="#F3F3F5" stroke-width="3.5" /></svg>
          <span>{view?.app_name ?? "Twyn"}</span>
        </div>

        <div class="device card">
          <Rings state={ring} label={connected ? "Phone and PC linked" : peer ? "Phone not reachable" : "No phone paired"} />
          <div class="who">
            <div class="name ellipsis">{peer?.name ?? "No phone yet"}</div>
            {#if peer}
              <div class={["state", { on: connected }]}>{linkText(peer)}</div>
            {:else}
              <div class="state">Scan the code to pair</div>
            {/if}
          </div>
          <div class="facts">
            {#if peer && battery != null}
              <span><Icon name="battery" size={15} />{battery}%{view.phone_status.charging ? " · charging" : ""}</span>
            {/if}
            {#if connected}
              <span><Icon name={peer.path === "relay" ? "globe" : "wifi"} size={15} />{peer.path === "relay" ? "Internet" : "Direct"}</span>
            {/if}
          </div>
        </div>

        <nav aria-label="Main">
          {#each nav as [id, label, icon]}
            <button class="navbtn" aria-current={page === id ? "page" : undefined} onclick={() => (page = id)}>
              <Icon name={icon} size={20} mode={page === id ? "solid" : "line"} />{label}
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
        <div class="foot ellipsis">{view?.me ?? ""}{view ? ` · v${view.version}` : ""}</div>
      </aside>

      <main>
        {#if !view}
          <p class="muted">Starting…</p>
        {:else if page === "pair"}
          <Pair {view} {justPaired} onDone={() => (page = "home")} />
        {:else if page === "home"}
          <Home {view} {peer} {say} {refresh} go={(p) => (page = p)} />
        {:else if page === "history"}
          <History {say} />
        {:else}
          <Settings {view} {theme} {say} {refresh} go={(p) => (page = p)} {checkUpdates} />
        {/if}
      </main>
    </div>
  </div>

  {#if toast}
    <div class={["snack", { bad: toast.bad }]} role="status">{toast.text}</div>
  {/if}
</div>

<style>
  .window { position: relative; height: 100%; overflow: hidden; }
  .wall { position: absolute; inset: 0; overflow: hidden; pointer-events: none; }
  .pic { position: absolute; inset: -60px; filter: var(--wall-filter); }
  .pic img, .pic :global(svg) { width: 100%; height: 100%; object-fit: cover; display: block; }
  .scrim { position: absolute; inset: 0; background: var(--scrim); }

  .frame { position: relative; height: 100%; display: flex; flex-direction: column; }
  .titlebar { height: 32px; flex: none; display: flex; }
  .wbtn { width: 46px; height: 32px; border: 0; border-radius: 0; background: transparent; color: #d0d0d5; padding: 0; }
  .wbtn:hover { background: var(--hover); }
  .wbtn.close:hover { background: #c42b1c; color: #fff; }
  .wbtn:focus-visible { outline-offset: -2px; }
  .body { flex: 1; display: flex; min-height: 0; }

  aside { width: 232px; flex: none; padding: 23px 12px 14px; display: flex; flex-direction: column; gap: 16px; }
  .brand { height: 36px; display: flex; align-items: center; gap: 10px; padding-left: 4px; font-family: "Segoe UI Variable Display", "Segoe UI", sans-serif; font-size: 20px; font-weight: 600; }
  .device { height: 148px; flex: none; padding: 16px; display: flex; flex-direction: column; justify-content: space-between; }
  .who { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .name { font-size: 15px; font-weight: 600; }
  .state { font-size: 12px; color: var(--faint); }
  .state.on { color: var(--ok); }
  .facts { display: flex; gap: 14px; font-size: 12px; color: var(--faint); min-height: 15px; }
  .facts span { display: inline-flex; align-items: center; gap: 6px; }

  nav { display: flex; flex-direction: column; gap: 2px; }
  .navbtn { position: relative; justify-content: flex-start; gap: 12px; height: 38px; padding: 0 12px; border: 0; background: transparent; font-size: 14px; color: #dadadf; }
  .navbtn:hover { background: rgba(255, 255, 255, 0.06); }
  .navbtn[aria-current="page"] { background: var(--nav-on); color: var(--text); font-weight: 600; }
  .navbtn[aria-current="page"] :global(svg) { color: var(--accent); }
  .navbtn[aria-current="page"]::before { content: ""; position: absolute; left: 0; top: 11px; width: 3px; height: 16px; border-radius: 3px; background: var(--accent); }
  .update { padding: 12px 14px; display: flex; flex-direction: column; gap: 6px; font-size: 13px; }
  .foot { padding: 0 4px; font-size: 12px; color: var(--faint); }

  main {
    flex: 1;
    min-width: 0;
    overflow: auto;
    padding: 22px 28px 28px;
    background: var(--layer-bg);
    border-top: 1px solid var(--layer-border);
    border-left: 1px solid var(--layer-border);
    border-top-left-radius: 8px;
  }
  .snack { position: fixed; bottom: 20px; left: 50%; transform: translateX(-50%); background: #2b2b30; border: 1px solid rgba(255, 255, 255, 0.12); color: var(--text); padding: 10px 16px; border-radius: 8px; font-size: 13px; box-shadow: 0 8px 28px rgb(0 0 0 / 0.4); }
  .snack.bad { border-color: var(--bad); }
</style>
