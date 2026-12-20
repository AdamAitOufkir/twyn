<script>
  import { onMount } from "svelte";
  import { api, ago, historyLine, thumbSrc } from "./api.js";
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
  <button class="ghost" onclick={clearAll}><Icon name="trash" size={18} mode="line" />Clear</button>
</div>

<label class="search row">
  <Icon name="search" size={16} />
  <span class="sr-only">Search history</span>
  <input type="search" placeholder="Search files, clipboard and notifications" bind:value={query} oninput={typed} />
</label>
<div class="row chips" role="group" aria-label="Show">
  {#each chips as [k, label]}
    <button class="chip" aria-pressed={kind === k} onclick={() => { kind = k; load(); }}>{label}</button>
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
          <div class="kicon"><Icon name={icon[it.kind]} size={25} /></div>
        {/if}
        <div class="grow">
          <div class="ellipsis title selectable">{it.title}</div>
          <div class="ellipsis small faint">{historyLine(it)}</div>
        </div>
        <span class="faint small">{ago(it.at_ms)}</span>
        {#if it.kind === "Clipboard" && it.payload}
          <button class="ghost icon" title="Copy" aria-label="Copy" onclick={() => { api.copyText(it.payload); say("Copied"); }}><Icon name="copy" size={18} mode="line" /></button>
        {:else if it.kind === "File" && it.payload}
          <button class="ghost icon" title="Open" aria-label="Open" onclick={() => api.openPath(it.payload)}><Icon name="file" size={18} mode="line" /></button>
          <button class="ghost icon" title="Show in folder" aria-label="Show in folder" onclick={() => api.revealPath(it.payload)}><Icon name="folder" size={18} mode="line" /></button>
        {/if}
        <button class="ghost icon" title="Delete" aria-label="Delete" onclick={() => remove(it)}><Icon name="trash" size={18} mode="line" /></button>
      </div>
    {/each}
  </div>
{:else}
  <p class="faint empty">{query || kind ? "Nothing matches." : "Your history is empty. Files, clipboard items and notifications show up here."}</p>
{/each}

<style>
  .head { margin-bottom: 16px; }
  .search { height: 36px; background: var(--field); border: 1px solid var(--ctl-border); border-radius: 8px; padding: 0 12px; color: var(--muted); max-width: 820px; }
  .search:focus-within { border-bottom: 2px solid var(--accent); }
  .search input { border: 0; background: transparent; padding: 0; height: 100%; }
  .search input:focus { border: 0; }
  .search input:focus-visible { outline: none; }
  .chips { gap: 6px; margin: 12px 0 8px; flex-wrap: wrap; }
  .chip { height: 30px; border-radius: 999px; padding: 0 14px; }
  .chip[aria-pressed="true"] { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  .day { margin: 18px 0 8px; }
  .list { max-width: 820px; }
  .item { display: flex; align-items: center; gap: 10px; padding: 9px 12px; border-top: 1px solid var(--line); }
  .item:first-child { border-top: 0; }
  .kicon { width: 30px; height: 30px; display: grid; place-items: center; flex: none; }
  .thumb { width: 30px; height: 30px; border-radius: 8px; object-fit: cover; flex: none; background: rgba(255,255,255,0.08); }
  .title { font-weight: 500; }
  .small { font-size: 12px; }
  .empty { margin-top: 30px; }
</style>
