<script>
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, size, ago, thumbSrc } from "./api.js";
  import Icon from "./Icon.svelte";

  let { view, peer, say, refresh } = $props();
  let dragging = $state(false);
  let replies = $state({});

  async function send(paths) {
    if (!paths?.length) return;
    try {
      const n = await api.sendFiles(paths);
      say(`Sending ${n} file${n === 1 ? "" : "s"}…`);
    } catch (e) {
      say(String(e), true);
    }
  }

  async function browse() {
    const picked = await open({ multiple: true, title: "Send files to your phone" });
    if (picked) send(Array.isArray(picked) ? picked : [picked]);
  }

  async function sendClip() {
    try {
      say(await api.sendClipboard());
    } catch (e) {
      say(String(e), true);
    }
  }

  async function toggle(key) {
    await api.saveSettings({ ...view.settings, [key]: !view.settings[key] });
    refresh();
  }

  async function reply(n, actionId) {
    const text = (replies[n.key] ?? "").trim();
    if (!text) return;
    await api.notificationAct(n.key, actionId, text);
    replies[n.key] = "";
    say("Reply sent");
  }

  onMount(() => {
    const un = getCurrentWebview().onDragDropEvent((e) => {
      const t = e.payload.type;
      if (t === "enter" || t === "over") dragging = true;
      else if (t === "leave") dragging = false;
      else if (t === "drop") {
        dragging = false;
        send(e.payload.paths);
      }
    });
    return () => un.then((f) => f());
  });

  const pct = (t) => (t.size ? Math.min(100, Math.round((t.done / t.size) * 100)) : 0);
  const offline = $derived(peer && peer.state !== "connected");
</script>

<div class="row head">
  <h1>Home</h1>
  <div class="grow"></div>
  {#if offline}
    <button class="ghost" onclick={() => api.syncNow().then(refresh)} title="Look for your phone again">
      <Icon name="refresh" size={16} />Retry
    </button>
  {/if}
</div>

{#if offline}
  <div class="banner card">
    <strong>{peer.name} isn't reachable right now.</strong>
    <span class="muted">
      {view.settings.relay_url
        ? "Notifications and clipboard will be delivered when it's back. Files need both devices online."
        : "Make sure both are on the same Wi-Fi, or set up the internet relay in Settings to connect from anywhere."}
    </span>
  </div>
{/if}

<div class="grid">
  <section class="col">
    <button class="drop" class:dragging onclick={browse}>
      <div class="drop-icon"><Icon name="upload" size={26} /></div>
      <div class="drop-title">Drop files to send to your phone</div>
      <div class="muted">or <span class="link">browse</span> · also from Explorer: right-click → Send to</div>
    </button>

    <div class="row actions">
      <button onclick={sendClip}><Icon name="clip" size={16} />Send clipboard</button>
      <div class="grow"></div>
      <label class="row muted small-label" title="Copied text goes both ways">
        Text
        <span class="switch">
          <input type="checkbox" checked={view.settings.clipboard_auto} onchange={() => toggle("clipboard_auto")} />
          <span></span>
        </span>
      </label>
      <label class="row muted small-label" title="Screenshots and copied images go both ways">
        Screenshots
        <span class="switch">
          <input type="checkbox" checked={view.settings.screenshots} onchange={() => toggle("screenshots")} />
          <span></span>
        </span>
      </label>
    </div>

    <h2>Transfers</h2>
    <div class="card list">
      {#each view.transfers as t (t.id)}
        <div class="item">
          {#if t.preview && t.location}
            <img class="thumb" src={thumbSrc("f", t.location)} alt="" loading="lazy" decoding="async" />
          {:else}
            <div class="ficon" class:in={t.incoming}><Icon name={t.incoming ? "arrowIn" : "arrowOut"} size={16} /></div>
          {/if}
          <div class="grow">
            <div class="ellipsis name">{t.name}</div>
            <div class="small-text muted">
              {#if t.state === "active"}
                {t.incoming ? "from" : "to"} {t.peer} · {pct(t)}% of {size(t.size)}
              {:else if t.state === "done"}
                {t.incoming ? "received" : "sent"} · verified · {size(t.size)}
              {:else}
                <span class="bad">{t.error ?? "failed"}</span>
              {/if}
            </div>
            {#if t.state === "active"}
              <div class="bar"><div style="width:{pct(t)}%"></div></div>
            {/if}
          </div>
          {#if t.state === "active"}
            <button class="ghost icon" title="Cancel" onclick={() => api.cancelTransfer(t.id)}><Icon name="x" size={16} /></button>
          {:else if t.location}
            <button class="ghost" onclick={() => api.openPath(t.location)}>Open</button>
            <button class="ghost" onclick={() => api.revealPath(t.location)}>Show in folder</button>
          {/if}
        </div>
      {:else}
        <div class="empty muted">Nothing yet. Files you send or receive show up here.</div>
      {/each}
    </div>
  </section>

  <section class="col">
    <div class="row">
      <h2 class="grow">Phone notifications</h2>
      {#if view.notifications.length}
        <button class="ghost small-btn" onclick={() => view.notifications.forEach((n) => api.notificationAct(n.key))}>Clear all</button>
      {/if}
    </div>
    <div class="card list">
      {#each view.notifications as n (n.key)}
        <div class="notif">
          <div class="row">
            {#if n.icon}<img src={n.icon} alt="" class="nicon" />{:else}<div class="nicon ph"><Icon name="bell" size={14} /></div>{/if}
            <span class="small-text muted grow ellipsis">{n.app_name} · {ago(n.posted_at_ms)}</span>
            <button class="ghost icon" title="Dismiss on both devices" onclick={() => api.notificationAct(n.key)}><Icon name="x" size={14} /></button>
          </div>
          {#if n.title}<div class="ntitle selectable">{n.title}</div>{/if}
          {#if n.body}<div class="nbody muted selectable">{n.body}</div>{/if}
          {#each n.actions.filter((a) => a[2]).slice(0, 1) as [id]}
            <form class="row reply" onsubmit={(e) => { e.preventDefault(); reply(n, id); }}>
              <input placeholder="Reply" bind:value={replies[n.key]} />
              <button class="primary" type="submit">Send</button>
            </form>
          {/each}
          {#if n.actions.some((a) => !a[2])}
            <div class="row wrap">
              {#each n.actions.filter((a) => !a[2]) as [id, label]}
                <button class="small-btn" onclick={() => api.notificationAct(n.key, id)}>{label}</button>
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <div class="empty muted">
          {view.settings.mirror_notifications
            ? "Notifications from your phone appear here and as Windows notifications."
            : "Notification mirroring is off in Settings."}
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .head { margin-bottom: 16px; }
  .banner { padding: 12px 14px; margin-bottom: 16px; display: flex; flex-direction: column; gap: 4px; background: var(--warn-soft); border-color: transparent; }
  .grid { display: grid; grid-template-columns: minmax(0, 1.25fr) minmax(0, 1fr); gap: 24px; }
  .col { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .drop { flex-direction: column; justify-content: center; gap: 6px; padding: 34px 16px; border: 1.5px dashed var(--line); border-radius: var(--radius); background: var(--card); width: 100%; }
  .drop:hover, .drop.dragging { border-color: var(--accent); background: var(--accent-soft); }
  .drop-icon { color: var(--accent); }
  .drop-title { font-weight: 600; font-size: 15px; }
  .link { color: var(--accent); }
  .actions { margin-bottom: 6px; }
  .small-label { font-size: 13px; gap: 8px; cursor: pointer; }
  .list { display: flex; flex-direction: column; overflow: hidden; }
  .item { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-top: 1px solid var(--line); }
  .item:first-child, .notif:first-child { border-top: 0; }
  .ficon { width: 32px; height: 32px; border-radius: 8px; display: grid; place-items: center; background: var(--card-2); color: var(--muted); flex: none; }
  .ficon.in { color: var(--accent); background: var(--accent-soft); }
  .thumb { width: 32px; height: 32px; border-radius: 8px; object-fit: cover; flex: none; background: var(--card-2); }
  .name { font-weight: 500; }
  .small-text { font-size: 12px; }
  .bad { color: var(--bad); }
  .bar { height: 4px; background: var(--card-2); border-radius: 4px; margin-top: 6px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); transition: width 0.3s; }
  .empty { padding: 18px 14px; font-size: 13px; }
  .notif { padding: 12px 14px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 4px; }
  .nicon { width: 18px; height: 18px; border-radius: 5px; flex: none; }
  .nicon.ph { display: grid; place-items: center; background: var(--card-2); color: var(--muted); }
  .ntitle { font-weight: 600; }
  .nbody { font-size: 13px; white-space: pre-wrap; max-height: 5.6em; overflow: hidden; }
  .reply { margin-top: 6px; gap: 6px; }
  .reply input { padding: 6px 10px; }
  .wrap { flex-wrap: wrap; gap: 6px; margin-top: 4px; }
  .small-btn { font-size: 12px; padding: 4px 10px; }
</style>
