<script>
  import { onMount } from "svelte";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, size, ago, historyLine, thumbSrc } from "./api.js";
  import Icon from "./Icon.svelte";

  let { view, peer, say, refresh, go } = $props();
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
    loadRecent();
    const offs = [un, api.on("history", loadRecent), api.on("changed", loadRecent)];
    return () => offs.forEach((p) => p.then((f) => f()));
  });

  // Running transfers are live; everything finished comes from the saved history,
  // so the list survives a restart. Screenshots travel as clipboard images.
  let recent = $state([]);
  const active = $derived(view.transfers.filter((t) => t.state === "active"));

  async function loadRecent() {
    try {
      const [files, clips] = await Promise.all([api.history("", "File", 30), api.history("", "Clipboard", 200)]);
      recent = [
        ...files.filter((it) => !/^(Sending|Receiving)/.test(it.detail)),
        ...clips.filter((it) => it.has_thumb),
      ]
        .sort((a, b) => b.at_ms - a.at_ms)
        .slice(0, 8);
    } catch {
      // The node is still starting; the next "changed" event tries again.
    }
  }

  const pct = (t) => (t.size ? Math.min(100, Math.round((t.done / t.size) * 100)) : 0);
  const offline = $derived(peer && peer.state !== "connected");
  const IMG = /\.(jpe?g|png|gif|webp|bmp|heic|avif)$/i;
  // Tile color and icon by what the file is.
  const kind = (name) => (/^screenshot/i.test(name) ? "shot" : IMG.test(name) ? "img" : "doc");
  const kindIcon = { shot: "shot", img: "image", doc: "file" };
</script>

<h1>Home</h1>

<div class="grid">
  <section class="col">
    <button class={["drop", { dragging }]} onclick={browse}>
      <Icon name="upload" size={34} />
      <span class="drop-title">Drop files to send to {peer?.name ?? "your phone"}</span>
      <span class="drop-sub">or <span class="link">browse</span> · or right-click a file in Explorer → Send to</span>
    </button>

    {#if offline}
      <div class="card banner" role="status">
        <div class="grow">
          <div class="banner-title">{peer.name} isn't reachable right now</div>
          <div class="hint">
            {view.settings.relay_url
              ? "Notifications and clipboard arrive when it's back. Files need both devices online."
              : "Make sure both are on the same Wi-Fi, or set up away-from-home in Settings."}
          </div>
        </div>
        <button onclick={() => api.syncNow().then(refresh)}><Icon name="refresh" size={16} />Retry</button>
      </div>
    {/if}

    <div class="row actions">
      <button onclick={sendClip}><Icon name="clip" size={16} />Send clipboard</button>
      <div class="grow"></div>
      <label class="tgl" title="Copied text goes both ways">
        Text
        <span class="switch">
          <input type="checkbox" checked={view.settings.clipboard_auto} onchange={() => toggle("clipboard_auto")} />
          <span></span>
        </span>
      </label>
      <label class="tgl" title="Screenshots and copied images go both ways">
        Screenshots
        <span class="switch">
          <input type="checkbox" checked={view.settings.screenshots} onchange={() => toggle("screenshots")} />
          <span></span>
        </span>
      </label>
    </div>

    <div class="row sub">
      <h2 class="grow">Files and screenshots</h2>
      {#if recent.length}<button class="ghost small" onclick={() => go("history")}>See all</button>{/if}
    </div>
    <div class="card">
      {#each active as t (t.id)}
        <div class="item">
          <div class="tile {kind(t.name)}"><Icon name={kindIcon[kind(t.name)]} size={28} /></div>
          <div class="grow">
            <div class="ellipsis name">{t.name}</div>
            <div class="hint">{t.incoming ? "From" : "To"} {t.peer} · {pct(t)}% of {size(t.size)}</div>
            <div class="bar" role="progressbar" aria-valuenow={pct(t)} aria-valuemin="0" aria-valuemax="100" aria-label="{t.name} progress"><div style="width:{pct(t)}%"></div></div>
          </div>
          <button class="ghost icon" aria-label="Cancel transfer" title="Cancel" onclick={() => api.cancelTransfer(t.id)}><Icon name="x" size={16} /></button>
        </div>
      {/each}
      {#each recent as it (it.id)}
        {@const k = it.kind === "Clipboard" ? "shot" : kind(it.title)}
        <div class="item">
          {#if it.has_thumb}
            <img class="tile" src={thumbSrc("h", it.id)} alt="" loading="lazy" decoding="async" />
          {:else}
            <div class="tile {k}"><Icon name={kindIcon[k]} size={28} /></div>
          {/if}
          <div class="grow">
            <div class="ellipsis name">{it.title}</div>
            <div class={["hint", "ellipsis", { bad: it.detail.startsWith("Failed") }]}>{historyLine(it)} · {ago(it.at_ms)}</div>
          </div>
          {#if it.kind === "File" && it.payload}
            <button class="ghost small" onclick={() => api.openPath(it.payload)}>Open</button>
            <button class="ghost icon" aria-label="Show in folder" title="Show in folder" onclick={() => api.revealPath(it.payload)}><Icon name="folder" size={18} mode="line" /></button>
          {/if}
        </div>
      {/each}
      {#if !active.length && !recent.length}
        <div class="empty">Nothing yet. Files and screenshots you send or receive show up here.</div>
      {/if}
    </div>
  </section>

  <section class="col">
    <div class="card">
      <div class="nhead">
        <h2 class="grow">Phone notifications</h2>
        {#if view.notifications.length}
          <button class="ghost small" onclick={() => view.notifications.forEach((n) => api.notificationAct(n.key))}>Clear all</button>
        {/if}
      </div>
      {#each view.notifications as n (n.key)}
        <article class="notif">
          <div class="napp">
            {#if n.icon}<img src={n.icon} alt="" class="nicon" />{:else}<span class="nicon ph"><Icon name="bell" size={11} /></span>{/if}
            <span class="grow ellipsis">{n.app_name} · {ago(n.posted_at_ms)}</span>
            <button class="ghost icon dismiss" aria-label="Dismiss on both devices" title="Dismiss on both devices" onclick={() => api.notificationAct(n.key)}><Icon name="x" size={14} /></button>
          </div>
          {#if n.title}<div class="ntitle selectable">{n.title}</div>{/if}
          {#if n.body}<div class="nbody selectable">{n.body}</div>{/if}
          {#each n.actions.filter((a) => a[2]).slice(0, 1) as [id]}
            <form class="row reply" onsubmit={(e) => { e.preventDefault(); reply(n, id); }}>
              <label class="grow"><span class="sr-only">Reply to {n.title || n.app_name}</span>
                <input placeholder="Reply" bind:value={replies[n.key]} />
              </label>
              <button class="primary" type="submit">Send</button>
            </form>
          {/each}
          {#if n.actions.some((a) => !a[2])}
            <div class="row wrap">
              {#each n.actions.filter((a) => !a[2]) as [id, label]}
                <button class="small" onclick={() => api.notificationAct(n.key, id)}>{label}</button>
              {/each}
            </div>
          {/if}
        </article>
      {:else}
        <div class="empty">
          {view.settings.mirror_notifications
            ? "Notifications from your phone appear here and as Windows notifications."
            : "Notification mirroring is off in Settings."}
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  h1 { margin-bottom: 16px; }
  .grid { display: grid; grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr); gap: 20px; }
  .col { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
  .drop { height: 148px; flex-direction: column; gap: 6px; border: 1.5px dashed var(--dz-border); border-radius: var(--radius); background: var(--dz-bg); width: 100%; color: var(--accent); padding: 0 16px; }
  .drop:hover { border-color: rgba(255, 255, 255, 0.4); background: var(--dz-bg); }
  .drop :global(svg) { color: var(--text); }
  .drop.dragging { border-color: var(--accent); background: var(--accent-soft); }
  .drop-title { font-size: 15px; font-weight: 600; color: var(--text); }
  .drop-sub { font-size: 13px; color: var(--faint); }
  .link { color: var(--accent); }
  .banner { display: flex; align-items: center; gap: 12px; padding: 12px 14px; }
  .banner-title { font-weight: 600; color: var(--warn); }
  .tgl { display: inline-flex; align-items: center; gap: 8px; font-size: 13px; color: var(--muted); cursor: pointer; margin-left: 8px; }
  .sub { margin: 4px 0 -6px; min-height: 28px; }
  .sub button { margin-right: -10px; }
  .sub h2 { margin: 0; }
  .item { display: flex; align-items: center; gap: 12px; padding: 10px 12px; border-top: 1px solid var(--line); }
  .item:first-child { border-top: 0; }
  .tile { width: 36px; height: 36px; border-radius: 8px; flex: none; display: grid; place-items: center; object-fit: cover; }
  /* Over a vivid theme, the icon's soft part says what kind of file it is. */
  .tile.img { --icon-body: var(--hue-img); }
  .tile.doc { --icon-body: var(--hue-doc); }
  .tile.shot { --icon-body: var(--hue-shot); }
  .name { font-weight: 500; }
  .hint { font-size: 12px; color: var(--faint); }
  .bad { color: var(--bad); }
  .bar { height: 3px; background: rgba(255, 255, 255, 0.14); border-radius: 3px; margin-top: 6px; overflow: hidden; }
  .bar div { height: 100%; background: var(--accent); border-radius: 3px; transition: width 300ms var(--ease); }
  .empty { padding: 18px 14px; font-size: 13px; color: var(--faint); }
  .nhead { display: flex; align-items: center; height: 44px; padding: 0 8px 0 14px; border-bottom: 1px solid var(--line); }
  .nhead h2 { color: var(--text); }
  .notif { padding: 12px 14px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 4px; }
  .nhead + .notif { border-top: 0; }
  .napp { display: flex; align-items: center; gap: 8px; font-size: 12px; color: var(--faint); height: 20px; }
  .nicon { width: 16px; height: 16px; border-radius: 4px; flex: none; }
  .nicon.ph { display: grid; place-items: center; background: rgba(255, 255, 255, 0.1); color: var(--muted); }
  .dismiss { width: 24px; height: 24px; margin-right: -6px; }
  .ntitle { font-weight: 600; }
  .nbody { font-size: 13px; color: var(--muted); white-space: pre-wrap; max-height: 5.6em; overflow: hidden; }
  .reply { margin-top: 6px; gap: 6px; }
  .reply label { display: flex; }
  .wrap { flex-wrap: wrap; gap: 6px; margin-top: 6px; }
</style>
