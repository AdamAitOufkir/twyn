<script>
  // The link mark, alive. Left ring: this PC. Right ring: the phone.
  //   linked   overlapping and completely still
  //   waiting  the right ring is dashed, slowly turns and leans in
  //   apart    the right ring is dashed, nothing moves
  // Going to or from "linked" plays the join or part animation once.
  import { untrack } from "svelte";

  let { state: link = "apart", width = 67, from = undefined, label } = $props();
  let shown = $state(untrack(() => from ?? link));
  let play = $state("");

  $effect(() => {
    const next = link;
    untrack(() => {
      if (next === shown) return;
      if (next === "linked") play = "join";
      else if (shown === "linked") play = "part";
      shown = next;
    });
  });

  // Joining ends with the glow, parting with the slide.
  function ended(e) {
    if (e.target.classList.contains(play === "join" ? "lens" : "r")) play = "";
  }
</script>

<svg
  class={["rings", shown, play]}
  {width}
  height={(width * 30) / 66}
  viewBox="0 0 66 30"
  role="img"
  aria-label={label}
  onanimationend={ended}
>
  <path class="lens" d="M22.750 7.090A11.250 11.250 0 0 1 22.750 22.910A11.250 11.250 0 0 1 22.750 7.090z" />
  <g class="l">
    <circle cx="14.750" cy="15" r="13" stroke="#F3F3F5" />
    <circle class="solid" cx="14.750" cy="15" r="13" stroke="var(--accent)" />
  </g>
  <g class="r">
    <g class="dash"><circle cx="30.750" cy="15" r="13" stroke="#B8B8BF" stroke-dasharray="4.100 4.068" /></g>
    <circle class="solid" cx="30.750" cy="15" r="13" stroke="#F3F3F5" />
  </g>
</svg>

<style>
  .rings { display: block; overflow: visible; flex: none; }
  circle { fill: none; stroke-width: 3.5; }
  .dash { transform-box: fill-box; transform-origin: center; }
  .lens { fill: var(--accent); opacity: 0; }

  .r { transform: translateX(20px); }
  .solid { opacity: 0; }
  .linked .r { transform: none; }
  .linked .solid { opacity: 1; }
  .linked .dash { opacity: 0; }

  .waiting:not(.part) .r { animation: lean 2.4s cubic-bezier(0.45, 0, 0.55, 1) infinite; }
  .waiting:not(.part) .l { animation: nod 2.4s cubic-bezier(0.45, 0, 0.55, 1) infinite; }
  .waiting .dash { animation: turn 9s linear infinite; }

  .join .r { animation: slide-in 760ms; }
  .join .solid { animation: show 360ms; }
  .join .dash { animation: hide 320ms; }
  .join .lens { animation: glow 1040ms 320ms; }

  .part .r { animation: slide-out 520ms cubic-bezier(0.4, 0, 0.1, 1); }
  .part .solid { animation: hide 440ms; }
  .part .dash circle { animation: show 440ms; }

  @keyframes lean { 50% { transform: translateX(16px); } }
  @keyframes nod { 50% { transform: translateX(1.5px); } }
  @keyframes turn { to { transform: rotate(360deg); } }
  @keyframes slide-in {
    0% { transform: translateX(20px); animation-timing-function: cubic-bezier(0.5, 0, 0.1, 1); }
    68% { transform: translateX(-1.6px); animation-timing-function: ease-in-out; }
    100% { transform: none; }
  }
  @keyframes slide-out { from { transform: none; } to { transform: translateX(20px); } }
  @keyframes show { from { opacity: 0; } to { opacity: 1; } }
  @keyframes hide { from { opacity: 1; } to { opacity: 0; } }
  @keyframes glow { 24% { opacity: 0.75; } 100% { opacity: 0; } }
</style>
