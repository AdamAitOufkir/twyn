<script>
  import { onMount } from "svelte";
  import { api, ago, thumbSrc } from "./api.js";
  import Icon from "./Icon.svelte";

  let { say } = $props();
  let query = $state("");
  let kind = $state(null);
  let items = $state([]);
  let timer;

  async function load() {
    try {
      const all = await api.history(query, kind === "Images" ? null : kind, 300);
      items = kind === "Images" ? all.filter((it) => it.has_thumb) : all;
    } catch {
      items = [];
    }
  }

  function typed() {
    clearTimeout(timer);
    timer = setTimeout(load, 150);
  }

  onMount(() => {
    load();
    const un = api.on("history", load);
    return () => un.then((f) => f());
  });

  function day(ms) {
    const d = new Date(ms), t = new Date();
    const y = new Date(); y.setDate(t.getDate() - 1);
    if (d.toDateString() === t.toDateString()) return "Today";
    if (d.toDateString() === y.toDateString()) return "Yesterday";
    return d.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  }

  const groups = $derived.by(() => {
    const g = [];
    for (const it of items) {
      const k = day(it.at_ms);
      if (!g.length || g.at(-1)[0] !== k) g.push([k, []]);
      g.at(-1)[1].push(it);
    }
    return g;
  });

  const icon = { File: "file", Clipboard: "clip", Notification: "bell" };
  const chips = [[null, "All"], ["Images", "Images"], ["File", "Files"], ["Clipboard", "Clipboard"], ["Notification", "Notifications"]];

  async function remove(it) {
    await api.historyDelete(it.id);
    load();
  }
  async function clearAll() {
    if (!confirm("Delete all history on this PC? This can't be undone.")) return;
    await api.historyClear();
    load();
  }
</script>

<div class="row head">
  <h1>History</h1>
  <div class="grow"></div>
  <button class="ghost" onclick={clearAll}><Icon name="trash" size={16} />Clear</button>
</div>

<div class="search row">
  <Icon name="search" size={16} />
  <input type="search" placeholder="Search files, clipboard and notifications" bind:value={query} oninput={typed} />
</div>
<div class="row chips">
  {#each chips as [k, label]}
    <button class="chip" class:on={kind === k} onclick={() => { kind = k; load(); }}>{label}</button>
  {/each}
</div>

{#each groups as [label, list]}
  <h2 class="day">{label}</h2>
  <div class="card list">
    {#each list as it (it.id)}
      <div class="item">
        {#if it.has_thumb}
          <img class="thumb" src={thumbSrc("h", it.id)} alt="" loading="lazy" decoding="async" />
        {:else}
          <div class="kicon"><Icon name={icon[it.kind]} size={16} /></div>
        {/if}
        <div class="grow">
          <div class="ellipsis title selectable">{it.title}</div>
          <div class="ellipsis small muted">{it.incoming ? "From" : "To"} {it.peer} · {it.detail}</div>
        </div>
        <span class="faint small">{ago(it.at_ms)}</span>
        {#if it.kind === "Clipboard" && it.payload}
          <button class="ghost icon" title="Copy" onclick={() => { api.copyText(it.payload); say("Copied"); }}><Icon name="copy" size={16} /></button>
        {:else if it.kind === "File" && it.payload}
          <button class="ghost icon" title="Open" onclick={() => api.openPath(it.payload)}><Icon name="file" size={16} /></button>
          <button class="ghost icon" title="Show in folder" onclick={() => api.revealPath(it.payload)}><Icon name="folder" size={16} /></button>
        {/if}
        <button class="ghost icon" title="Delete" onclick={() => remove(it)}><Icon name="trash" size={16} /></button>
      </div>
    {/each}
  </div>
{:else}
  <p class="muted empty">{query || kind ? "Nothing matches." : "Your history is empty. Files, clipboard items and notifications show up here."}</p>
{/each}

<style>
  .head { margin-bottom: 16px; }
  .search { background: var(--card); border: 1px solid var(--line); border-radius: 10px; padding: 0 12px; color: var(--muted); }
  .search input { border: 0; background: transparent; padding: 10px 0; }
  .search input:focus-visible { outline: none; }
  .chips { gap: 6px; margin: 12px 0 8px; }
  .chip { border-radius: 20px; padding: 5px 12px; font-size: 13px; }
  .chip.on { background: var(--accent-soft); border-color: transparent; color: var(--accent); font-weight: 600; }
  .day { margin: 18px 0 8px; }
  .list { overflow: hidden; }
  .item { display: flex; align-items: center; gap: 10px; padding: 9px 12px; border-top: 1px solid var(--line); }
  .item:first-child { border-top: 0; }
  .kicon { width: 30px; height: 30px; border-radius: 8px; background: var(--card-2); color: var(--muted); display: grid; place-items: center; flex: none; }
  .thumb { width: 30px; height: 30px; border-radius: 8px; object-fit: cover; flex: none; background: var(--card-2); }
  .title { font-weight: 500; }
  .small { font-size: 12px; }
  .empty { margin-top: 30px; }
</style>
