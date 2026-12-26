import type { PillFont } from "@/lib/types";

const loadedFonts = new Set<PillFont>();

export function ensurePillFontLoaded(font: PillFont): void {
  if (loadedFonts.has(font)) return;
  loadedFonts.add(font);

  switch (font) {
    case "instrument":
      void import("@/styles/fonts/instrument.css");
      break;
    case "dmSans":
      void import("@/styles/fonts/dm-sans.css");
      break;
    case "jakarta":
      void import("@/styles/fonts/jakarta.css");
      break;
    case "inter":
      void import("@/styles/fonts/inter.css");
      break;
    case "sfPro":
      void import("@/styles/fonts/sf-pro.css");
      break;
  }
}

export function ensurePopoverFontsLoaded(): void {
  ensurePillFontLoaded("instrument");
  ensurePillFontLoaded("dmSans");
}
