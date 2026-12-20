<script>
  // The built-in background pictures, and the small "Plain" preview.
  let { kind, width = "100%", height = "100%" } = $props();
  const uid = Math.random().toString(36).slice(2, 8);
</script>

{#if kind === "dusk"}
  <svg {width} {height} viewBox="0 0 1000 680" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs><linearGradient id="sk{uid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#1E2A55" /><stop offset="0.45" stop-color="#7A4E6E" /><stop offset="0.75" stop-color="#E08A62" /><stop offset="1" stop-color="#F6C08A" /></linearGradient></defs>
    <rect width="1000" height="680" fill="url(#sk{uid})" />
    <circle cx="640" cy="420" r="92" fill="#FFD7A3" />
    <path d="M0 470L120 380L230 440L360 330L480 430L600 360L720 450L850 350L1000 430V680H0Z" fill="#5A3F63" />
    <path d="M0 540L150 450L300 520L430 430L560 530L700 460L860 540L1000 480V680H0Z" fill="#35284A" />
    <path d="M0 600L200 540L380 610L560 560L760 620L1000 570V680H0Z" fill="#1C1830" />
  </svg>
{:else if kind === "coast"}
  <svg {width} {height} viewBox="0 0 1000 680" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <defs><linearGradient id="sk{uid}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0B2433" /><stop offset="0.55" stop-color="#1F6F78" /><stop offset="1" stop-color="#9AD8C8" /></linearGradient></defs>
    <rect width="1000" height="680" fill="url(#sk{uid})" />
    <circle cx="300" cy="190" r="54" fill="#EAF6F2" />
    <path d="M0 430C160 380 300 460 470 410S800 360 1000 420V680H0Z" fill="#2B8A82" />
    <path d="M0 500C200 450 360 540 560 490S860 450 1000 500V680H0Z" fill="#17545A" />
    <path d="M0 580C220 540 420 610 640 570S900 550 1000 590V680H0Z" fill="#0B3036" />
  </svg>
{:else}
  <svg {width} {height} viewBox="0 0 124 74" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
    <rect width="124" height="74" fill="#1C1C1F" />
    <rect x="40" y="0" width="84" height="74" fill="#252528" />
    <rect x="48" y="12" width="66" height="22" rx="4" fill="#2E2E32" />
    <rect x="48" y="40" width="66" height="22" rx="4" fill="#2E2E32" />
  </svg>
{/if}

<style>
  svg { display: block; }
</style>
