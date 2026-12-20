// Turns the Appearance settings and the phone's wallpapers into CSS variables.
//
// The window is always dark. Over a picture, the picture is blurred and dimmed,
// and dimmed more the brighter it is, so white text keeps at least 4.5:1 even
// on a white wallpaper (bright = 1). The accent picked from a wallpaper comes
// from the PC side already clamped so dark text on it stays readable.

export const DEFAULT_ACCENT = "#78AEF5";

// Every theme paints the whole window solid. Plain used to let Mica through, but
// then a leftover of the window's old frame showed as a pale box after maximizing.

// The built-in pictures (drawn by Art.svelte) and what we know about them.
// Dark, the default, is the Dusk picture muted, with the blue accent.
export const BUILT_IN = {
  dark: { art: "dusk", tint: DEFAULT_ACCENT, bright: 0.45, glass: "18,18,22" },
  dusk: { art: "dusk", tint: "#F4AE84", bright: 0.45, glass: "40,20,34" },
  coast: { art: "coast", tint: "#74D6C4", bright: 0.42, glass: "6,30,34" },
};

function rgb(hex) {
  const v = parseInt(hex.slice(1), 16);
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}

// A deep, see-through version of the accent for vivid glass cards.
function glassOf(hex) {
  return rgb(hex).map((c) => Math.round(c * 0.14 + 6)).join(",");
}

/**
 * @returns {{ vars: Record<string,string>, image: string|null, art: string|null,
 *            waiting: boolean, accent: string }}
 */
export function computeTheme(settings, wallpapers, imageUrl) {
  const theme = settings?.theme ?? "dark";
  const source = settings?.wallpaper_source === "home" ? "home" : "lock";
  const auto = !!settings?.wallpaper_auto_color;

  // Which picture: the phone's (chosen one, else the other one), else Dark.
  let w = null, image = null, waiting = false;
  if (theme === "wallpaper") {
    const other = source === "home" ? "lock" : "home";
    const got = wallpapers?.[source] ? source : wallpapers?.[other] ? other : null;
    if (got) {
      const info = wallpapers[got];
      w = { art: null, tint: info.tint, bright: info.bright, glass: glassOf(info.tint) };
      image = imageUrl(got, info.version);
    } else {
      w = BUILT_IN.dark;
      waiting = true;
    }
  } else {
    w = BUILT_IN[theme] ?? null; // "mica" (Plain) has no picture
  }

  const g = !!w;
  const vivid = theme === "dusk" || theme === "coast" || (theme === "wallpaper" && !waiting && settings?.wallpaper_style === "vivid");
  const accent = g && (theme !== "wallpaper" || auto) ? w.tint : DEFAULT_ACCENT;
  const bright = g ? Math.min(1, Math.max(0, w.bright)) : 0;
  const dim = (vivid ? 0.3 : 0.36) + bright * (vivid ? 0.36 : 0.34);
  const lift = (vivid ? 0.8 : 0.56) - bright * (vivid ? 0.15 : 0.12);
  const cardA = (vivid ? 0.5 : 0.36) + bright * 0.12;
  const sat = vivid ? 160 : 125;
  const hue = (h) => (vivid ? h : accent);

  const vars = {
    "--accent": accent,
    "--accent-soft": accent + (vivid ? "30" : "24"),
    "--root-bg": g ? "#141416" : "#1C1C1F",
    "--card": g ? `rgba(${vivid ? w.glass : "18,18,22"},${cardA.toFixed(2)})` : "rgba(255,255,255,0.05)",
    "--card-blur": g ? `blur(30px) saturate(${sat}%)` : "none",
    "--card-border": g ? "rgba(255,255,255,0.12)" : "rgba(255,255,255,0.08)",
    "--card-hi": g ? "rgba(255,255,255,0.12)" : "rgba(255,255,255,0.06)",
    "--muted": g ? "#DEDEE3" : "#C4C4CA",
    "--faint": g ? "#D2D2D8" : "#B4B4BA",
    "--line": g ? "rgba(255,255,255,0.1)" : "rgba(255,255,255,0.06)",
    "--ctl": g ? "rgba(255,255,255,0.1)" : "rgba(255,255,255,0.06)",
    "--field": g ? "rgba(0,0,0,0.3)" : "rgba(0,0,0,0.25)",
    "--nav-on": vivid ? accent + "30" : `rgba(255,255,255,${g ? 0.1 : 0.07})`,
    "--dz-border": `rgba(255,255,255,${g ? 0.28 : 0.18})`,
    "--dz-bg": g ? "rgba(255,255,255,0.04)" : "rgba(255,255,255,0.025)",
    "--layer-bg": g ? "rgba(255,255,255,0.025)" : "rgba(255,255,255,0.035)",
    "--layer-border": g ? "rgba(255,255,255,0.1)" : "rgba(255,255,255,0.06)",
    "--wall-filter": `blur(${vivid ? 16 : 20}px) saturate(${vivid ? 1.3 : 0.7}) brightness(${lift.toFixed(2)})`,
    "--scrim": `rgba(14,12,18,${dim.toFixed(2)})`,
    "--hue-img": hue("#F4AE84"),
    "--hue-doc": hue("#78AEF5"),
    "--hue-shot": hue("#74D6C4"),
  };
  return { vars, image, art: g && !image ? w.art : null, waiting, accent };
}
