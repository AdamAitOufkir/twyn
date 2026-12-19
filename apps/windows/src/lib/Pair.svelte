<script>
  import { onMount } from "svelte";
  import { api } from "./api.js";
  import Icon from "./Icon.svelte";

  let { view, say, onDone } = $props();
  let code = $state(null);
  let error = $state(null);
  let now = $state(Date.now());

  async function fresh() {
    error = null;
    try {
      code = await api.beginPairing();
    } catch (e) {
      error = String(e);
    }
  }

  onMount(() => {
    fresh();
    const t = setInterval(() => {
      now = Date.now();
      if (code && now > code.expires_at_ms) fresh();
    }, 1000);
    return () => {
      clearInterval(t);
      api.cancelPairing();
    };
  });

  const left = $derived(code ? Math.max(0, Math.round((code.expires_at_ms - now) / 1000)) : 0);
  const mmss = $derived(`${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`);
</script>

<div class="wrap">
  <div class="text">
    <h1>Pair your phone</h1>
    <p class="muted lead">Takes about 20 seconds. Everything stays end-to-end encrypted between your two devices.</p>
    <ol>
      <li><span class="n">1</span><div><strong>Install {view.app_name} on your phone</strong><div class="muted">Open the APK you copied to it (see the README).</div></div></li>
      <li><span class="n">2</span><div><strong>Open it and tap “Scan code”</strong><div class="muted">Your phone and this PC don't need to be on the same network.</div></div></li>
      <li><span class="n">3</span><div><strong>Point the camera at this code</strong><div class="muted">This window switches to Home when you're paired.</div></div></li>
    </ol>
    {#if view.peers.length}
      <button class="ghost" onclick={onDone}>Back to Home</button>
    {/if}
  </div>

  <div class="qr card">
    {#if error}
      <p class="bad">{error}</p>
      <button onclick={fresh}>Try again</button>
    {:else if code}
      <div class="svg">{@html code.svg}</div>
      <div class="row foot">
        <span class="muted">New code in {mmss}</span>
        <div class="grow"></div>
        <button class="ghost" onclick={fresh}><Icon name="refresh" size={16} />New code</button>
      </div>
      {#if !view.settings.relay_url}
        <p class="hint muted">No internet relay set up: your phone must be on the same Wi-Fi to pair.</p>
      {/if}
    {:else}
      <p class="muted">Making a code…</p>
    {/if}
  </div>
</div>

<style>
  .wrap { display: flex; gap: 40px; align-items: center; justify-content: center; min-height: 100%; flex-wrap: wrap; }
  .text { max-width: 380px; }
  .lead { margin: 8px 0 22px; line-height: 1.45; }
  ol { list-style: none; padding: 0; margin: 0 0 18px; display: flex; flex-direction: column; gap: 16px; }
  li { display: flex; gap: 12px; line-height: 1.4; }
  .n { width: 26px; height: 26px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; font-weight: 600; font-size: 13px; flex: none; }
  .qr { padding: 20px; width: 340px; display: flex; flex-direction: column; gap: 10px; align-items: stretch; }
  .svg { background: #fff; border-radius: 10px; padding: 6px; }
  .svg :global(svg) { width: 100%; height: auto; display: block; }
  .foot { font-size: 13px; }
  .hint { font-size: 12px; margin: 0; }
  .bad { color: var(--bad); }
</style>
