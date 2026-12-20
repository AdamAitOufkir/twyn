<script>
  import { untrack } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, linkText, wallSrc, RELAY_DEPLOY_URL, RELAY_HELP_URL } from "./api.js";
  import Icon from "./Icon.svelte";
  import Art from "./Art.svelte";

  let { view, theme, say, refresh, go, checkUpdates } = $props();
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

  const themes = [
    ["dark", "Dark"],
    ["wallpaper", "Phone wallpaper"],
    ["dusk", "Dusk"],
    ["coast", "Coast"],
    ["mica", "Plain"],
  ];
  // The "Phone wallpaper" tile shows the real picture once the phone has sent one.
  const wallThumb = $derived.by(() => {
    const w = view.wallpapers ?? {};
    const pick = s.wallpaper_source === "home" ? (w.home ? "home" : w.lock ? "lock" : null) : w.lock ? "lock" : w.home ? "home" : null;
    return pick ? wallSrc(pick, w[pick].version) : null;
  });
  const phoneName = $derived(view.peers.at(-1)?.name ?? "Your phone");

  // Arrow keys move between options in a radio group, as Windows does.
  function arrows(e, options, current, set) {
    const step = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const i = (options.indexOf(current) + step + options.length) % options.length;
    set(options[i]);
    requestAnimationFrame(() => e.currentTarget.querySelector('[aria-checked="true"]')?.focus());
  }

  const retention = [[7, "1 week"], [30, "30 days"], [90, "3 months"], [365, "1 year"], [0, "Forever"]];
</script>

<h1>Settings</h1>

<section>
  <h2>Appearance</h2>
  <div class="group">
    <div class="line col">
      <span id="theme-label">Theme</span>
      <div class="tiles" role="radiogroup" aria-labelledby="theme-label"
        onkeydown={(e) => arrows(e, themes.map((t) => t[0]), s.theme, (v) => save({ theme: v }))}>
        {#each themes as [id, label]}
          <button class="tilebtn" role="radio" aria-checked={s.theme === id} tabindex={s.theme === id ? 0 : -1} onclick={() => save({ theme: id })}>
            <span class="thumb">
              {#if id === "wallpaper" && wallThumb}
                <img src={wallThumb} alt="" />
              {:else if id === "wallpaper"}
                <span class="nopic"><Icon name="phone" size={22} /></span>
              {:else if id === "dark"}
                <span class="muted-pic"><Art kind="dusk" width="124" height="74" /></span>
              {:else}
                <Art kind={id} width="124" height="74" />
              {/if}
            </span>
            {label}
          </button>
        {/each}
      </div>
    </div>
    {#if s.theme === "wallpaper"}
      {#if theme?.waiting}
        <div class="line notice">
          <Icon name="phone" size={23} />
          <div class="grow">
            <div>Waiting for your phone's wallpaper</div>
            <div class="hint">In {view.app_name} on {phoneName}, open Settings and turn on “Send wallpaper to the PC”. Dark is shown until it arrives.</div>
          </div>
        </div>
      {/if}
      <div class="line">
        <Icon name="image" size={23} />
        <div class="grow"><div id="src-label">Wallpaper</div><div class="hint">{phoneName} sends it again when it changes.</div></div>
        <div class="seg" role="radiogroup" aria-labelledby="src-label"
          onkeydown={(e) => arrows(e, ["lock", "home"], s.wallpaper_source, (v) => save({ wallpaper_source: v }))}>
          <button role="radio" aria-checked={s.wallpaper_source !== "home"} tabindex={s.wallpaper_source !== "home" ? 0 : -1} onclick={() => save({ wallpaper_source: "lock" })}>Lock screen</button>
          <button role="radio" aria-checked={s.wallpaper_source === "home"} tabindex={s.wallpaper_source === "home" ? 0 : -1} onclick={() => save({ wallpaper_source: "home" })}>Home screen</button>
        </div>
      </div>
      <label class="line">
        <Icon name="palette" size={23} />
        <div class="grow"><div>Colors from wallpaper</div><div class="hint">Picks the accent from your wallpaper. Bright wallpapers are dimmed more, so text stays readable.</div></div>
        <span class="state">{s.wallpaper_auto_color ? "On" : "Off"}</span>
        <span class="switch"><input type="checkbox" checked={s.wallpaper_auto_color} onchange={(e) => save({ wallpaper_auto_color: e.currentTarget.checked })} /><span></span></span>
      </label>
      <div class="line">
        <Icon name="palette" size={23} />
        <div class="grow"><div id="style-label">Style</div><div class="hint">Vivid keeps more of the wallpaper's color.</div></div>
        <div class="seg" role="radiogroup" aria-labelledby="style-label"
          onkeydown={(e) => arrows(e, ["muted", "vivid"], s.wallpaper_style, (v) => save({ wallpaper_style: v }))}>
          <button role="radio" aria-checked={s.wallpaper_style !== "vivid"} tabindex={s.wallpaper_style !== "vivid" ? 0 : -1} onclick={() => save({ wallpaper_style: "muted" })}>Muted</button>
          <button role="radio" aria-checked={s.wallpaper_style === "vivid"} tabindex={s.wallpaper_style === "vivid" ? 0 : -1} onclick={() => save({ wallpaper_style: "vivid" })}>Vivid</button>
        </div>
      </div>
    {/if}
  </div>
</section>

<section>
  <h2>This PC</h2>
  <div class="group">
    <label class="line">
      <Icon name="pc" size={23} />
      <div class="grow"><div>Name</div><div class="hint">How your phone shows this PC.</div></div>
      <input class="short" value={s.device_name} onchange={(e) => save({ device_name: e.currentTarget.value.trim() || s.device_name })} />
    </label>
    <div class="line">
      <Icon name="folder" size={23} />
      <div class="grow"><div>Save received files to</div><div class="hint ellipsis selectable">{s.download_dir}</div></div>
      <button onclick={pickFolder}>Change…</button>
    </div>
    <label class="line">
      <Icon name="power" size={23} />
      <div class="grow"><div>Start with Windows</div><div class="hint">Runs quietly in the tray. Uses almost no memory when the window is closed.</div></div>
      <span class="state">{s.start_at_login ? "On" : "Off"}</span>
      <span class="switch"><input type="checkbox" checked={s.start_at_login} onchange={(e) => save({ start_at_login: e.currentTarget.checked })} /><span></span></span>
    </label>
  </div>
</section>

<section>
  <h2>Sync</h2>
  <div class="group">
    <label class="line">
      <Icon name="clip" size={23} />
      <div class="grow"><div>Copied text</div><div class="hint">Copy here, paste on your phone. Text you copy on the phone arrives here.</div></div>
      <span class="state">{s.clipboard_auto ? "On" : "Off"}</span>
      <span class="switch"><input type="checkbox" checked={s.clipboard_auto} onchange={(e) => save({ clipboard_auto: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <Icon name="shot" size={23} />
      <div class="grow"><div>Screenshots and copied images</div><div class="hint">Take a screenshot or copy an image here, paste it on your phone. Works while connected. Turn on “Send screenshots to the PC” on the phone for the other way.</div></div>
      <span class="state">{s.screenshots ? "On" : "Off"}</span>
      <span class="switch"><input type="checkbox" checked={s.screenshots} onchange={(e) => save({ screenshots: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <Icon name="bell" size={23} />
      <div class="grow"><div>Phone notifications</div><div class="hint">As Windows notifications, with reply where the app supports it.</div></div>
      <span class="state">{s.mirror_notifications ? "On" : "Off"}</span>
      <span class="switch"><input type="checkbox" checked={s.mirror_notifications} onchange={(e) => save({ mirror_notifications: e.currentTarget.checked })} /><span></span></span>
    </label>
    <label class="line">
      <Icon name="history" size={23} />
      <div class="grow"><div>Keep history for</div></div>
      <select class="short" value={s.history_days} onchange={(e) => save({ history_days: +e.currentTarget.value })}>
        {#each retention as [d, label]}<option value={d}>{label}</option>{/each}
      </select>
    </label>
  </div>
</section>

<section>
  <h2>Away from home</h2>
  <div class="group">
    {#if s.relay_url && !relayEditing}
      <div class="line">
        <Icon name="globe" size={23} />
        <div class="grow">
          <div>On</div>
          <div class="hint ellipsis selectable">Relay: {s.relay_url}</div>
        </div>
        <button onclick={() => { relayEditing = true; relayInput = s.relay_url; relayError = ""; }}>Change</button>
        <button onclick={turnOffRelay}>Turn off</button>
      </div>
      {#if relayJustSet}
        <div class="line notice">
          <Icon name="check" size={23} />
          <div class="grow">
            <div>Your relay works. Now pair your phone again.</div>
            <div class="hint">Your phone learns the relay address from the pairing code. Scan a new code once, then it works anywhere.</div>
          </div>
          <button class="primary" onclick={() => go("pair")}>Pair again</button>
        </div>
      {/if}
    {:else}
      <div class="line">
        <Icon name="globe" size={23} />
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
          <label for="relay-url">Paste the address</label>
          <input id="relay-url" class="wide" placeholder="https://twyn-relay.yourname.workers.dev" bind:value={relayInput}
            aria-invalid={relayError ? "true" : undefined} aria-describedby={relayError ? "relay-error" : undefined}
            onkeydown={(e) => e.key === "Enter" && relayInput.trim() && checkRelay()} />
          {#if relayError}<div id="relay-error" class="hint bad">{relayError}</div>{/if}
        </div>
        <button class="primary" disabled={!relayInput.trim() || relayChecking} onclick={checkRelay}>{relayChecking ? "Checking…" : "Check and save"}</button>
      </div>
      <div class="line plain">
        <span class="grow hint">Your relay only passes along encrypted data. It can't read your messages or files.</span>
        {#if relayEditing}<button onclick={() => { relayEditing = false; relayError = ""; }}>Cancel</button>{/if}
        <button class="ghost" onclick={() => api.openLink(RELAY_HELP_URL)}>Help</button>
      </div>
    {/if}
  </div>
</section>

<section>
  <h2>No network</h2>
  <div class="group">
    <label class="line">
      <Icon name="wifi" size={23} />
      <div class="grow"><div>Direct link without any network</div><div class="hint">{hotspotText}</div></div>
      <span class="state">{s.wifi_direct ? "On" : "Off"}</span>
      <span class="switch"><input type="checkbox" checked={s.wifi_direct} onchange={(e) => save({ wifi_direct: e.currentTarget.checked })} /><span></span></span>
    </label>
  </div>
</section>

<section>
  <h2>Paired phones</h2>
  <div class="group">
    {#each view.peers as p (p.id)}
      <div class="line">
        <Icon name="phone" size={23} />
        <div class="grow"><div>{p.name}</div><div class="hint">{linkText(p)}</div></div>
        <button onclick={() => unpair(p)}>Unpair</button>
      </div>
    {:else}
      <div class="line"><span class="grow hint">No phone paired yet.</span></div>
    {/each}
    <div class="line">
      <Icon name="plus" size={23} />
      <div class="grow"><div>Pair another phone</div><div class="hint">Shows a new code to scan.</div></div>
      <button onclick={() => go("pair")}>Pair</button>
    </div>
  </div>
</section>

<p class="about">
  {view.app_name} {view.version} · listening on port {view.lan_port} · {saving ? "Saving…" : "Changes save automatically"}
  {#if view.updates}
    · <button class="ghost link" onclick={runUpdateCheck}>Check for updates</button> {updateText}
  {/if}
</p>

<style>
  h1 { margin-bottom: 16px; }
  section { margin-bottom: 18px; max-width: 820px; }
  h2 { margin-bottom: 8px; }
  .group { display: flex; flex-direction: column; gap: 4px; }
  .line {
    display: flex;
    align-items: center;
    gap: 16px;
    min-height: 62px;
    padding: 10px 16px;
    background: var(--card);
    -webkit-backdrop-filter: var(--card-blur);
    backdrop-filter: var(--card-blur);
    border: 1px solid var(--card-border);
    box-shadow: inset 0 1px 0 var(--card-hi);
    border-radius: 8px;
    cursor: default;
  }
  .line.col { flex-direction: column; align-items: flex-start; gap: 10px; padding: 14px 16px 16px; }
  .line.plain { min-height: 48px; }
  label.line { cursor: pointer; }
  .hint { font-size: 12px; color: var(--faint); margin-top: 2px; line-height: 1.4; }
  .state { font-size: 13px; color: var(--faint); }
  .short { width: 260px; flex: none; }
  .wide { width: 100%; margin-top: 8px; }
  .step { width: 24px; height: 24px; border-radius: 50%; background: var(--accent-soft); color: var(--text); display: grid; place-items: center; font-size: 12px; font-weight: 600; flex: none; align-self: flex-start; margin-top: 2px; }
  .notice { border-color: color-mix(in srgb, var(--accent) 45%, transparent); }
  .bad { color: var(--bad); }
  .tiles { display: flex; gap: 14px; flex-wrap: wrap; }
  .tilebtn { height: auto; padding: 0; border: 0; background: transparent; flex-direction: column; align-items: flex-start; gap: 6px; font-size: 12px; color: var(--muted); }
  .tilebtn:hover { background: transparent; }
  .tilebtn:hover .thumb { outline-color: rgba(255, 255, 255, 0.4); }
  .thumb { display: block; width: 124px; height: 74px; border-radius: 8px; overflow: hidden; outline: 1px solid rgba(255, 255, 255, 0.18); }
  .nopic { display: grid; place-items: center; height: 100%; background: #26262b; color: var(--muted); }
  .muted-pic { display: block; filter: saturate(0.7) brightness(0.45); }
  .thumb img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .tilebtn[aria-checked="true"] { color: var(--text); font-weight: 600; }
  .tilebtn[aria-checked="true"] .thumb { outline: 2px solid var(--accent); outline-offset: 2px; }
  .tilebtn:focus-visible { outline: none; }
  .tilebtn:focus-visible .thumb { outline: 2px solid var(--text); outline-offset: 2px; }
  .about { font-size: 12px; color: var(--faint); }
  .link { height: auto; padding: 0 2px; font-size: 12px; color: var(--accent); }
</style>
