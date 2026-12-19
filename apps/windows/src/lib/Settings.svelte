<script>
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, linkText, RELAY_DEPLOY_URL, RELAY_HELP_URL } from "./api.js";

  let { view, say, refresh, go, checkUpdates } = $props();
  // A plain copy to edit. view.settings is a reactive proxy, which structuredClone can't copy.
  let s = $state(untrack(() => $state.snapshot(view.settings)));
  let saving = $state(false);

  async function save(patch) {
    Object.assign(s, patch);
    saving = true;
    try {
      await api.saveSettings($state.snapshot(s));
      await refresh();
    } catch (e) {
      say(String(e), true);
    } finally {
      saving = false;
    }
  }

  async function pickFolder() {
    const dir = await open({ directory: true, title: "Where should received files go?", defaultPath: s.download_dir });
    if (dir) save({ download_dir: dir });
  }

  async function unpair(p) {
    if (!confirm(`Unpair ${p.name}? You'll need to scan a new code to connect again.`)) return;
    await api.unpair(p.id);
    refresh();
  }

  const hotspotText = $derived.by(() => {
    const h = view.hotspot;
    if (h === "On") return "Ready. Your phone can connect without Wi-Fi or mobile data.";
    if (h === "Starting") return "Starting…";
    if (h === "Off") return view.peers.length ? "Off" : "Starts after you pair a phone";
    return "Not available on this PC: " + (h.Failed ?? "unknown error");
  });

  // Away-from-home (bring your own relay)
  let relayInput = $state("");
  let relayEditing = $state(false);
  let relayChecking = $state(false);
  let relayError = $state("");
  let relayJustSet = $state(false);

  async function checkRelay() {
    relayError = "";
    relayChecking = true;
    try {
      const url = await api.checkRelay(relayInput);
      await save({ relay_url: url });
      relayEditing = false;
      relayJustSet = true;
      relayInput = "";
    } catch (e) {
      relayError = String(e);
    } finally {
      relayChecking = false;
    }
  }

  async function turnOffRelay() {
    if (!confirm("Turn off away-from-home? Your phone will only connect on the same Wi-Fi.")) return;
    relayJustSet = false;
    await save({ relay_url: "" });
  }

  let updateText = $state("");
  async function runUpdateCheck() {
    updateText = "Checking…";
    updateText = await checkUpdates(true);
  }

  const retention = [[7, "1 week"], [30, "30 days"], [90, "3 months"], [365, "1 year"], [0, "Forever"]];
</script>

<h1>Settings</h1>

<section>
  <h2>This PC</h2>
  <div class="card group">
    <label class="line">
      <div class="grow"><div>Name</div><div class="hint">How your phone shows this PC.</div></div>
      <input class="short" value={s.device_name} onchange={(e) => save({ device_name: e.currentTarget.value.trim() || s.device_name })} />
    </label>
    <div class="line">
      <div class="grow"><div>Save received files to</div><div class="hint ellipsis selectable">{s.download_dir}</div></div>
      <button onclick={pickFolder}>Change…</button>
    </div>
    <label class="line">
      <div class="grow"><div>Start with Windows</div><div class="hint">Runs quietly in the tray. Uses almost no memory when the window is closed.</div></div>
      <span class="switch"><input type="checkbox" checked={s.start_at_login} onchange={(e) => save({ start_at_login: e.currentTarget.checked })} /><span></span></span>
    </label>
  </div>
</section>

<section>
  <h2>Sync</h2>
  <div class="card group">
    <label class="line">
      <div class="grow"><div>Sync copied text</div><div class="hint">Copy here, paste on your phone. Text you copy on the phone arrives here.</div></div>
      <span class="switch"><input type="checkbox" checked={s.clipboard_auto} onchange={(e) => save({ clipboard_auto: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <div class="grow"><div>Screenshots and copied images</div><div class="hint">Take a screenshot or copy an image here, paste it on your phone. Works while connected. Turn on “Send screenshots to the PC” on the phone for the other way.</div></div>
      <span class="switch"><input type="checkbox" checked={s.screenshots} onchange={(e) => save({ screenshots: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <div class="grow"><div>Show phone notifications</div><div class="hint">As Windows notifications, with reply where the app supports it.</div></div>
      <span class="switch"><input type="checkbox" checked={s.mirror_notifications} onchange={(e) => save({ mirror_notifications: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <div class="grow"><div>Keep history for</div></div>
      <select class="short" value={s.history_days} onchange={(e) => save({ history_days: +e.currentTarget.value })}>
        {#each retention as [d, label]}<option value={d}>{label}</option>{/each}
      </select>
    </label>
  </div>
</section>

<section>
  <h2>Away from home</h2>
  <div class="card group">
    {#if s.relay_url && !relayEditing}
      <div class="line">
        <div class="grow">
          <div>On</div>
          <div class="hint ellipsis selectable">Relay: {s.relay_url}</div>
        </div>
        <button onclick={() => { relayEditing = true; relayInput = s.relay_url; relayError = ""; }}>Change</button>
        <button onclick={turnOffRelay}>Turn off</button>
      </div>
      {#if relayJustSet}
        <div class="line notice">
          <div class="grow">
            <div>Your relay works. Now pair your phone again.</div>
            <div class="hint">Your phone learns the relay address from the pairing code. Scan a new code once, then it works anywhere.</div>
          </div>
          <button class="primary" onclick={() => go("pair")}>Pair again</button>
        </div>
      {/if}
    {:else}
      <div class="line">
        <div class="grow">
          <div>Set up away-from-home</div>
          <div class="hint">On the same Wi-Fi, {view.app_name} works with no setup. To also connect over mobile data or another network, run your own free relay on Cloudflare. It takes about two minutes.</div>
        </div>
      </div>
      <div class="line">
        <div class="step">1</div>
        <div class="grow">
          <div>Deploy your relay</div>
          <div class="hint">Opens Cloudflare in your browser. Sign in or create a free account, then click Deploy. When it's done, copy the address that ends in workers.dev.</div>
        </div>
        <button onclick={() => api.openLink(RELAY_DEPLOY_URL)}>Open Cloudflare</button>
      </div>
      <div class="line">
        <div class="step">2</div>
        <div class="grow">
          <div>Paste the address</div>
          <input class="wide" placeholder="https://twyn-relay.yourname.workers.dev" bind:value={relayInput}
            onkeydown={(e) => e.key === "Enter" && relayInput.trim() && checkRelay()} />
          {#if relayError}<div class="hint bad">{relayError}</div>{/if}
        </div>
        <button class="primary" disabled={!relayInput.trim() || relayChecking} onclick={checkRelay}>{relayChecking ? "Checking…" : "Check and save"}</button>
      </div>
      <div class="line hint">
        <span class="grow">Your relay only passes along encrypted data. It can't read your messages or files.</span>
        {#if relayEditing}<button onclick={() => { relayEditing = false; relayError = ""; }}>Cancel</button>{/if}
        <button class="ghost" onclick={() => api.openLink(RELAY_HELP_URL)}>Help</button>
      </div>
    {/if}
  </div>
</section>

<section>
  <h2>No network</h2>
  <div class="card group">
    <label class="line">
      <div class="grow"><div>Direct link without any network</div><div class="hint">{hotspotText}</div></div>
      <span class="switch"><input type="checkbox" checked={s.wifi_direct} onchange={(e) => save({ wifi_direct: e.currentTarget.checked })} /><span></span></span>
    </label>
  </div>
</section>

<section>
  <h2>Paired phones</h2>
  <div class="card group">
    {#each view.peers as p (p.id)}
      <div class="line">
        <div class="grow"><div>{p.name}</div><div class="hint">{linkText(p)}</div></div>
        <button onclick={() => unpair(p)}>Unpair</button>
      </div>
    {:else}
      <div class="line hint">No phone paired yet.</div>
    {/each}
  </div>
</section>

<p class="faint about">
  {view.app_name} {view.version} · listening on port {view.lan_port} · {saving ? "Saving…" : "Changes save automatically"}
  {#if view.updates}
    · <button class="ghost link" onclick={runUpdateCheck}>Check for updates</button> {updateText}
  {/if}
</p>

<style>
  h1 { margin-bottom: 18px; }
  section { margin-bottom: 22px; max-width: 760px; }
  h2 { margin-bottom: 8px; }
  .group { overflow: hidden; }
  .line { display: flex; align-items: center; gap: 16px; padding: 12px 16px; border-top: 1px solid var(--line); cursor: default; }
  .line:first-child { border-top: 0; }
  label.line { cursor: pointer; }
  .hint { font-size: 12px; color: var(--muted); margin-top: 2px; }
  .short { width: 260px; flex: none; }
  .about { font-size: 12px; }
  .wide { width: 100%; margin-top: 8px; }
  .step { width: 24px; height: 24px; border-radius: 50%; background: var(--accent-soft); color: var(--accent); display: grid; place-items: center; font-size: 12px; font-weight: 600; flex: none; align-self: flex-start; margin-top: 2px; }
  .notice { background: var(--accent-soft); }
  .bad { color: var(--bad); }
  .link { padding: 0 2px; font-size: 12px; color: var(--accent); }
</style>
